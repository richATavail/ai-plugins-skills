# Budgets, and how important a piece is

Draft, planned. Nothing of it is built, and the person has not said yes to it. This is a part of [foreman's specification](README.md).

It covers how much work may go on at once, how much it may use, and how much care a piece is worth. Jobs are not meant: these wait in [The
line](410-the-line.md). How many may hold one role is in [Roles, places and shifts](020-roles-and-places.md).

## The idea

Two questions are easily mixed up. *How much can go on now?* is about the computer, the subscription, and how much one lead can keep in
view. *How good does this have to be?* is about the piece. The first is a budget, the second an importance, and neither says anything of the
other.

1. **A budget of work is like a box of tokens.** Whoever begins takes some, and puts them back when it is over. Is the box empty, the next
   one waits.
2. **A budget of usage is an amount for a time.** Once it is used up, nothing new begins until the next day or month, or until the person
   raises it.
3. **Importance is a level with a name**, and no number. The project says once what each level means: which steps, by whom, and up to which
   cost.

## Words

| Word | Meaning |
| --- | --- |
| **Work budget** | How many tokens may be out at once: for everything of the person's, for a project, or for one area of a role in it. |
| **Token** | What is taken for one agent or worker at work. |
| **Usage budget** | An amount, at list prices, that may be used in a day, a week or a month: for everything, or for a project. Where another part says "the budget", it is this one. |
| **Level** | How important a piece is, by a name that the project gave. |

## Rules

### How much goes on at once

**BUD-1** The person sets a work budget for all projects together, for one project, or both. A project can set a smaller one for itself, and
one for each area that a role has in it. Whoever begins needs tokens in each that holds for it. Is none set, nothing is counted.
*Why:* the largest says what the person can bear, the small ones keep two leads from getting in each other's way. And somebody with one chat
should not have to think of it.

**BUD-2** Each agent and each worker takes its tokens when it begins, and gives them back when its stretch is over (END), however it ends.
That is one, unless the settings name more for a role or a model. What it waits for meanwhile plays no part. These take none: a chat,
whoever decides on one event (ESC-6), and a job.
*Why:* who waits for a build goes on in a minute, and the token would be gone by then. And if the one who decides had to wait for a token,
those who hold them might wait for the decision.

**BUD-3** Whoever started helpers and waits for them is counted as the larger of two: its own tokens, or those of its helpers together. Its
first helper always begins.
*Why:* else each of several could hold the last tokens and wait for a helper that never gets one.

**BUD-4** Is there no token, a worker waits, and an agent of a chat is refused, as ROL-14 says it of places. Whoever waits holds neither a
folder nor a place. First come the steps of pieces that have begun, then new pieces, and among each of these whoever asked first; the person
can put one first. While the first one waits, nobody begins who needs tokens from the same budget that it lacks. One that needs more than
there are in all is counted as needing all.
*Why:* a piece that is nearly done is worth more than two that are half done. And if small ones always passed by, the large one would never
have its turn.

**BUD-5** To make a budget smaller ends nobody. Until enough is over, nobody begins. That somebody waits for a token is said in those words,
with who holds them in this project, and that others do if it is the budget of all (TLD-9).
*Why:* as in ROL-14: what is half done is not thrown away for a number.

### How much is used

**BUD-6** Is a usage budget used up, no step, worker or agent begins for which it holds, as far as foreman can refuse it. What is at work
goes on to its end. It begins anew by the calendar of the computer, a weekly one with the limit of the host if that is weekly. What costs
are not known is shown beside the sum, and never counted as nothing.
*Why:* half a review cost money and is worth nothing.

**BUD-7** Budgets for all projects are the person's. Of a project's own file a budget counts at once if it is smaller than what held before,
and else once the person allowed it (CAP-9). No session hears amounts of other projects, nor the sum (TLD-9).
*Why:* a cloned project must not be able to use up the month.

**BUD-8** A part of a subscription cannot be given to a project. foreman knows from the host how much of a limit is used in all, and not by
whom. What can be set is at which percentage of the limit a project begins nothing new, and an amount at list prices. The view says with
that amount that the host may count otherwise.
*Why:* a share that is guessed would hold up one project for what another one did.

### How important a piece is

**BUD-9** A level says which workflow a piece has, which role does each of its steps, whether a second reviewer looks that does not know of
the first, and what the piece may cost before it goes up (question 6 of [Deciding on events](040-deciding-on-events.md)). It can say nothing
else. All rules hold at each level: nobody releases their own work, and a finding is a finding.
*Why:* whoever reads "light" has to know that less was looked at, and not that other rules held.

**BUD-10** The project names its levels, in an order, and the one that holds where nothing is said. Three come along:

| Level | For | What it means |
| --- | --- | --- |
| **light** | what is thrown away, or seen by nobody else | quick checks, and no review |
| **usual** | everything else, and what holds where nothing is said | quick checks and a review |
| **careful** | what cannot be taken back, as stored data, or what many build on | besides that a second review that does not know of the first, and the full checks before it is joined |

*Why:* three can be kept in mind. With ten, each piece would begin with a talk about its number.

**BUD-11** The project can say which level a piece has at least: by its kind, by the area, and by the files it changes. Comes a piece under
a higher one by what it changed, it is raised, and that is shown. foreman never lowers one. Without a setting, a piece that touches the
lead's list (ESC-2) is *usual* at least.
*Why:* a small mend turns out to change how data is stored. That is only seen once it is there.

**BUD-12** Whoever begins a piece says its level. Only who may change its bounds (`piece.bounds`), and whose own work it is not, changes it
later, with a reason. Is it raised, the steps that are new are done as well, and what has passed already counts on. Is it lowered, findings
that are open stay open.
*Why:* nobody should be able to escape a review that went badly by calling the piece unimportant.

**BUD-13** A reviewer is not told the level, and a piece with no review says so wherever it is shown, also after it landed.
*Why:* who hears that it does not matter looks less closely. And later somebody wants to know which code nobody ever looked at.

**BUD-14** For each level the view shows what its pieces cost by step, how many findings their reviews had, and how many faults were later
found in what had landed, as far as a ticket names the piece it came from.
*Why:* whether a second review is worth its price can only be seen from what it found.

## How each rule is held

| How | Rules |
| --- | --- |
| **Refused** | BUD-1 to 7 and 9 to 13 for workers and steps. For agents of a chat only if the host can refuse them (ROL-14); else they are *seen* |
| **Seen** | BUD-8 and 14; what an agent uses while it is at work |
| **Told** | nothing |

## Two cases

- **Three leads on one subscription.** The person sets 8 tokens for all, and 4 for the project with two leads. One of these asks for a fifth
  worker: it waits, though 3 tokens are free in all. When the review of the other lead is over, it begins.
- **A mend that grew.** It began as *light*. Then it changed the file that holds the tables. It is *careful* now: after the checks come two
  reviews. The page says by which file.

## What it would change elsewhere

- [Who is told what](330-who-is-told.md): numbers 4 and 15 mean the usage budget. New: that a worker waits for a token for longer than the
  time *patience* goes along, and the person gets a line.
- [Capabilities](030-capabilities.md): a level is set with `piece.begin`, and changed with `piece.bounds`.

## To decide

1. **What a token is for.** Proposed is one for each agent, whatever its model. A heavier model could count two; then the budget says
   something of usage too, but nobody can tell any more how many are at work.
2. **Whether a wait for tokens may be passed by.** Proposed is no. It is fair and simple, and now and then a token lies idle.

## Not proven yet

- Whether an agent of a chat can be refused (ROL-14).
- Whether three levels are enough, and whether *light* without any review is right for anything in a project like this one.
