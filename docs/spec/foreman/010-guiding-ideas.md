# The ideas that all parts build on

Draft. This is a part of [foreman's specification](README.md), and the one to read first. It says what must hold in foreman, ledger-pane and
adversarial-review alike, and not how the programs do it.

The other parts say in detail what follows from these ideas for one subject. If a rule of another part goes against one of these, one of the
two is wrong, and the person decides which. A new feature is first written as a part of this specification, and held against this page.

## What foreman is for

A person has several agents work on a project, some of them for hours. They should be able to leave, and on coming back to see what was
done, by whom and why, what waits for them, and what nobody sees to. In between, no agent should need the person to remember something for
it.

## The ideas

### What decides

**ARC-1** What a program can be certain of is a rule, and runs by itself. What words or a situation mean is read by an agent, which says
what it took them for. What is unclear to the agent is asked, and only what rests on the answer waits.
*Why:* a program that guesses is wrong without knowing it. An agent can see that something is unclear, and a question costs a minute. That
it says what it understood lets somebody correct it.

**ARC-2** Each question that a program answers is worked out in one place, and all three programs go by that answer.
*Why:* where two places answer the same question, they disagree one day, and nobody can say which is right.

**ARC-3** "Not known" is an answer of its own. It is said in these words, and is never turned into a yes, a no, or silence.
*Why:* whoever reads "nobody is at work" acts on it. Whoever reads "not known" goes and looks.

**ARC-4** What a program can work out is not put to a model. What needs a model goes to the cheapest that was shown to do it well on past
cases, and no text or tool is bent to make a weaker one manage.
*Why:* usage is limited, and most of it is spent by agents at work. But a mistake costs more than the cheaper model saved, so the trial
comes first.

### What is kept

**ARC-5** The record is what holds, and no agent's memory is. Whatever somebody needs to go on with the work is in the record, so that one
who begins afresh can go on from there.
*Why:* chats are compacted, closed and lost. What was only in one of them is then done twice or not at all.

**ARC-6** What happened, what follows from it at this moment, and who was told of it are three things. Only the first is written down as
having happened ([110](110-at-work-and-over.md)).
*Why:* most of the faults found in foreman came from mixing them.

**ARC-7** Nothing is hidden. What nobody sees to is shown as a warning from the moment in which that is so. It is never moved, given to
somebody else or dropped in silence, and it does not go by being looked at ([330](330-who-is-told.md), TLD-18).
*Why:* foreman is there to make things known and plain to see. What is missing from a list looks the same as what is done.

**ARC-8** An action that somebody must know of later, or that foreman has to act on, is registered before it is done: who, what, what for,
and where ([130](130-registered-intent.md)). What foreman can see by itself is not asked for.
*Why:* afterwards nobody can tell a deliberate change from a mistake. But agents who have to fill in a form for everything fill it in
without thinking.

### Who may do what

**ARC-9** A role is not the one who holds it. What may be done, what is addressed to somebody, and how many may do it at once belong to the
role and its places. Who did something belongs to the one who did it ([020](020-roles-and-places.md)).
*Why:* the agent behind a role changes several times a day. An instruction that was given to the agent would be lost with it.

**ARC-10** A role is a composition of capabilities, and nothing else: what is not in it is refused ([030](030-capabilities.md)). Anybody can
make roles of their own; those that come along are an example. No rule and no program goes by the name of a role.
*Why:* a text that asks an agent not to do something is overlooked one day, most of all by a small model.

**ARC-11** Whoever did the work never releases it from what a check or a reviewer asked: they neither put a finding off nor call it not
right, and neither hold a result good nor leave a step out. That is decided by somebody else, and where there is nobody else, by the person.
Whose work something is, is said in CAP-4.
*Why:* whoever did it wants to be done, and sees it with the same eyes that overlooked the mistake.

**ARC-12** These are the person's alone, and need a yes of theirs that binds ([310](310-whose-words.md), WRD-5):

| What | That is |
| --- | --- |
| **to publish** | a release, a push to where others fetch from, and anything that others can read from then on |
| **to delete** | files, branches, records or results that somebody made, and that cannot be had back from what is kept. What the programs made for themselves, and what a rule here says goes after a time, is not meant (REV-13, LED-10) |
| **settings of theirs** | what stands in their own files, and the permissions of Claude Code |
| **third parties** | to write to somebody, to file something, or to order or pay for something in their name |
| **new features** | that one is built, and the specification that it is built by |

They can give such a yes once for all work of one kind (WRD-7). No project, no role and no agent can give it in their place.
*Why:* these cannot be taken back, or others see them, or they change what the whole work is for.

### How it fits other projects

**ARC-13** How a project works is its own to set. Fixed for all is only what others have to rely on. What comes along with foreman is a
default, and it works without any settings. Each part says which of its rules a project can change.

| Fixed | A project's to set |
| --- | --- |
| whose words are the person's, and what only they may do | which roles there are, what each may do, in which areas, and how many places each has, as far as the person allows it |
| that a place has one holder, and that foreman sees itself when something is over | what a role may do, up to what the person's own settings allow |
| that nothing is hidden, and that what is not known is called so | what a chat takes and does when it clocks in |
| that whoever did the work does not release it | who decides on what happens, by what, and when that goes up |
| that who decided something, and why, is kept | the steps of the work, and what has to be registered besides |

*Why:* the way in which one person works is an example and no rule. But a list of warnings that can be switched off, or a place with two
holders, is of no use to anybody.

**ARC-14** Each of the three programs works without the other two. What it then cannot know or do, it says. Each record is written only by
the code of the program it belongs to, and the others read it by that program's own way of reading.
*Why:* people install one of them. And a record that two programs write by rules of their own goes wrong in a way that neither sees.

**ARC-17** What can be done in the three programs is one list, with one name for each action, whoever does it and by whatever way. That list
is the public API, documented and with a version of its own ([060](060-the-public-api.md)). What is special to the program in which agents
live, as Claude Code, stands behind one boundary ([050](050-hosts.md)).
*Why:* then an agent of another maker can take part with a role like any other, and nothing has to be built a second time for it.

### What a rule is worth

**ARC-15** Of each rule it is said how it is held: **refused**, where foreman can prevent the action; **seen**, where it can only find out
afterwards and shows it; or **told**, where it can only ask for it. The READMEs say it too. Where a part has no table for that, this holds:
what it demands of a program, the program keeps to; what it demands of an agent or a session is told, as far as no capability is named with
it. Nothing that is only told is shown as if it were certain.
*Why:* an agent with a free shell can go around nearly everything. Whoever believes in a lock that is none stops looking.

**ARC-16** The rule comes first. Where the code does otherwise, the code is changed; where the rule turns out to be wrong, the rule is
changed, with the person, and then the code. That something exists already is no reason for either.
*Why:* correct design is worth more than the work that is there.

## Where the programs guess today

By ARC-1 each of these goes. The right column says what takes its place.

| The guess | In its place |
| --- | --- |
| a reply means yes since it holds certain words | the session reads it and says what it took it for (WRD-8) |
| a number at the beginning of a reply is the option | certain only if nothing else stands there; else the session reads it (WRD-8) |
| a prompt is an answer of the person's since it begins in a certain way | the door by which it came (WRD-1) |
| a shell command made a ticket since it looks like one that does | the tracker is asked (LED-8) |
| a ticket is gone since a list does not name it | the tracker is asked for that one (LED-7) |
| a question is answered since an agent wrote something | the session says whether it answers, asks back, or will see to it later (LED-9) |
| a review found the code good since its conclusion begins with "ready" | the value that the reviewer gave, and not its words |
| one of several agents may have stopped a job | foreman says that it does not know which one did (ARC-3) |
| a piece is meant since a title names it | whoever begins the work says which piece it is for; what was not said is not known |
| a job needs 8 GB since nobody said how much | what the same command took before; else it is said that the figure is assumed ([410](410-the-line.md)) |

## What is not decided here

How much work may go on at once by cost, and how important the quality of a piece is, will be a part of its own.
