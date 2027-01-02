# The public API: what somebody outside can rely on

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how the programs do it.

It has the rules for the public API and its documentation. The documentation itself is another thing: it is written for somebody who wants
to call foreman and does not care how it works. This specification says what must hold inside, and why.

## The idea

| | Specification | API documentation |
| --- | --- | --- |
| **For** | whoever builds the programs | whoever calls them |
| **Says** | what must hold, and why | what can be called, what goes in, what comes out |
| **Changes** | whenever a rule turns out to be wrong | with a version, and by rules of its own |
| **Made** | by hand | from the code, with examples by hand |

1. **The API is a list of actions.** Each has a name of its own, the same everywhere, and says which [capability](030-capabilities.md) it
   needs. Several actions can need the same one. What is promised are the names of the actions and their forms.
2. **What is documented is promised, and nothing else is.** What the parts of the programs say to each other is internal.
3. **It has a version of its own.** Somebody who wrote for it can go on working while foreman changes.

## Words

| Word | Meaning |
| --- | --- |
| **Public** | Documented, and promised for a version. |
| **Caller** | Whoever uses the API from outside: a program, an integration, an agent of another host. |
| **Form** | The names, kinds and values of what goes in and comes out. |
| **To break** | To change something so that a caller who held to the documentation no longer works. |

## Rules

### What it is

**API-1** Each public action has a description in one place in the code: its name, what it is for, what goes in, what comes out, which
refusals there are, which capability it needs, and since which version it is there. The text of a tool, the help in the terminal and the
documentation are made from it. An action without one cannot be called.
*Why:* today the same action is described in four places by hand, and they drift apart.

**API-2** There is one way to call, and one documentation, for all three programs, with a part for each. Each program answers for its own
record alone (ARC-14). If one of them is not installed, its actions say so.
*Why:* a caller should not have to learn three ways. But who installs the ledger alone must be able to use it.

**API-3** The same question holds for everybody: who asks, and may they (CAP-7). By the API nobody gets what they would not get by a tool.
What is the person's has no public action, and is named in the documentation as not possible. Nothing that comes in through the API counts
as the person's words (WRD).
*Why:* the API is a door like the others, and the one that strangers know best.

**API-4** An answer has its form, and may have words for people beside it. Names and values in the form are promised; the words may change
at any time and a caller must not go by them. What is not known is a value of its own in the form, and so is each kind of refusal.
*Why:* who has to read sentences to see whether something worked guesses wrong one day.

**API-5** What holds for all calls is the same everywhere: how the project is named, how a long list comes in parts, how times are written,
how the same order given twice is known as one, and what a caller can wait for instead of asking again and again.
*Why:* then somebody who has learned one action has learned them all.

### Versions

**API-6** The API has a version of its own, apart from that of the programs: a first figure that goes up when something breaks a caller, and
a second one that goes up when something is added. A caller says for which it was written. A caller that says nothing is told which there
are, and gets no answer.
*Why:* foreman gets a new version each week. A caller wants to know whether it has to do something, and mostly the answer is no.

**API-7** A caller must be able to live with what is added: a new action, a new field, and a new value where the documentation says that
more may come. All else breaks: to take away, to rename, to demand more, to mean something else by the same name, and to refuse what was
allowed, unless it was never documented that it is.
*Why:* this line has to be drawn before, for afterwards each side draws it where it suits them.

**API-8** Each version stays for at least 180 days after the next one came out, however many come in that time. Who calls with it is told
with each answer until when it works, and the person sees which callers use it. What had to go sooner, since it let somebody do harm, is
said in the release notes with the reason.
*Why:* a caller is often written by somebody who is not there any more.

**API-9** A change that breaks a caller while the first figure stays the same fails the build: of each version that still works the last
descriptions are kept, and the new ones are held against them.
*Why:* nobody breaks a caller on purpose. It happens with a better name for something.

### The documentation

**API-10** The documentation is made for each version that works, and says at its top which one it is for and what is new in it. It has for
each action what API-1 names, and an example. Each example is run as a test. It names no person, project or address, and says of each thing
what foreman cannot prevent or cannot know, where that matters to a caller.
*Why:* an example that does not work costs somebody an afternoon, and us their trust.

**API-11** An action can be public as *on trial*. That is said in the documentation and in each answer, and it may change or go without a
new first figure. None stays on trial for more than two versions: it is promised then, or it goes.
*Why:* some forms can only be found with somebody who uses them. But what is on trial for ever is a promise that nobody wants to give.

## How each rule is held

| How | Rules |
| --- | --- |
| **Refused** | API-1 to 4, 6, 8, and by the build 7, 9 and 10 |
| **Seen** | which callers use which version |
| **Told** | that a caller goes by the form and not by the words |

## Not proven yet

- Whether 180 days are right. Nobody calls the API from outside today.
- Whether the forms that the three programs use among each other now are good enough to be promised. They are looked through one by one;
  none becomes public only because it is there.
