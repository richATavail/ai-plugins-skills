# Hosts: where agents live

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how the programs do it.

It covers what foreman needs of the programs that agents live in, what is special to each of them, and what holds where one cannot do
something.

## The idea

A **host** is the program in which an agent or a chat lives. Claude Code is the first, and so far the only one. The rules of all other parts
are made for any host: they say what foreman has to know, and not how Claude Code tells it.

1. **One boundary.** All that is special to a host stands behind it, in one place in the code and in one table here.
2. **A host says what it can do.** What it cannot is *not known*, or that way does not exist there, and the person sees it.
3. **The way in is the same for all.** Whoever can call the [public API](060-the-public-api.md) can take part, with a role like anybody
   else.

## Words

| Word | Meaning |
| --- | --- |
| **Host** | The program in which a chat, an agent or a worker lives. |
| **Ability** | One thing that foreman can learn from a host, or have it do. |
| **Host's part** | The code that knows one host, and nothing else does. |

## What foreman asks of a host

| Ability | Needed for | Where the host cannot |
| --- | --- | --- |
| to say who asks: which chat, which agent, which worker | capabilities, and who did something (CAP-7, ROL-2) | the less that is known, the less is allowed |
| to say by which way words came | whose words count (WRD-1) | nothing from there counts as the person's. They answer in foreman's view or in the ledger's |
| to say that an agent or a worker began, goes on, waits, and ended, and how | who is at work (END) | its process and its last word decide; else *not known* |
| to start, to tell something, to end an agent or a worker | workflows, events (ESC-6) | no step is given to that host by foreman; somebody can begin one by hand |
| to refuse to have one started | the number of places (ROL-14) | one too many is seen, and not prevented |
| to wake a chat, or to give it something along | messages (TLD) | what is due stands on the state page, and the person gets a line |
| to show a line in a chat that costs nothing | what the person is told (TLD) | it is a warning in the view |
| to say what was used: tokens, cost, size of the context | cost, bounds (question 6), marks of the context | *not known*, and never zero |
| to compact | TLD-17 | the person is told that they have to do it |
| to say how much of a usage limit is used, and that one ended something | END-26, TLD 14 | nothing is said of limits there |
| to say that a chat was resumed, cleared or forked | ROL-6, LED-2 | it is another chat; the person can have it take over |
| to limit tools and files for an agent | what foreman cannot refuse itself (CAP-13) | this is said with each role that is used there |

What Claude Code can do of this, by which means, and since which version, stands beside the code of its part, and in the README as far as it
matters to the person.

## Rules

**HST-1** No rule and no definition of another part, and no other module of the programs, knows a host by name; a check in the build looks
for that. What is a fact of one host, as the name of a file, a state or a command, stands in its part. Only where a part says what was tried
or is not proven yet, it names the host and its version. Where `/clear` or `/foreman on` stands in a rule, the way in which the host at hand
does the same is meant.
*Why:* what is known in forty places is changed in thirty-nine. And a second host would mean to write half of it anew.

**HST-2** A host's part says for each ability whether the host has it, and since which version. Where it does not, or where it cannot be
found out, what the table says holds. No other module works around a missing ability by itself.
*Why:* a guess that replaces a missing sign looks like a sign afterwards.

**HST-3** What a host says is turned into the words of this specification at the boundary: begun, at work, waits, over and how. What it says
and the host's part does not know is *not known*, and is kept as it was said.
*Why:* hosts change their words with an update. Then one place has to learn them, and until it has, nobody is taken for finished who is not.

**HST-4** Of a host that cannot show that words came from the person, nothing counts as theirs, however plain it looks. That is said where
the host is set up, and with each decision that waits for them there.
*Why:* this is the one thing that cannot be made up for later. An approval that a program gave is acted upon.

**HST-5** Which models, efforts and prices there are belongs to the host. A role names a host beside its model and effort. If nothing is
named, it is that of the chat or the workflow that it is started from. If a host is not there or not signed in, this is said before anything
is begun, and nothing goes to another one by itself.
*Why:* a model of the same name can cost something else elsewhere. And where code is sent is for the person to say, not for a program that
found the first one busy.

**HST-6** An integration from outside is nobody special. It calls the public API, holds a role, has a shift, and its work has a beginning
and an end by the same rules. The person makes a key for it, which names the integration, the project and the roles that it may take, and
can end that key at any time. It is shown to them once, and foreman keeps only what it needs to know it again. With the key the integration
takes a place and gives it back. Gives it no sign for the time *silence*, it counts as unheard, like a session. Its stretch is over when it
gives the place back, when it begins anew with the same key, and has the place again by that, or when the person ends the key. It is named
as what it is wherever something of it is shown.
*Why:* a door of its own would be one that nobody watches.

**HST-7** What is sent to a host is what its agents need for their work. Nothing of one project is given to an agent of another, whatever
its host, and no key, sign-in or address of a host stands in the record or in a message.
*Why:* several hosts mean several companies. The person chose each of them for certain work.

## How each rule is held

| How | Rules |
| --- | --- |
| **Refused** | HST-2, 4, 5, 6, and of HST-7 that keys are kept |
| **Seen** | HST-1, by a check in the build; HST-3, where a host says something unknown |
| **Told** | what an agent sends elsewhere from its shell |

## Not decided here

Which other host comes first, and how somebody writes the part for one, are features of their own.
