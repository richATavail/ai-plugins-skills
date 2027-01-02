# Reviews

Draft. This is the eighth part of foreman's specification. It says what must hold, not how the programs do it. Where a program does
otherwise, the program is wrong until the rule is changed. It is a part for adversarial-review, which makes the reviews, and for foreman,
which goes by them.

It covers what a review is, when it is over, what becomes of its findings, and what stays of it. When a review is done for a piece, and how
long it counts, is in [When a result counts](what-counts.md).

## The idea

A review is the word of somebody who did not write the code, on exactly the code that they saw.

1. **What the reviewer said is never changed.** What became of it stands beside it, with who said so and why.
2. **Each finding stands in one place,** from when it was found until it is over, also when another review looks at it again.
3. **Who wrote the code does not release it from what the reviewer asks.**
4. **What was not looked at is never shown as looked at.** A review that failed, broke off or cannot be read is none.
5. **A review outlives the folder it was made in, and not what was built for it.**

## Words

| Word | Meaning |
| --- | --- |
| **Review** | One look by one reviewer or several at one state. |
| **State** | The code as it was at one moment, all of it, as in [When a result counts](what-counts.md), and what it is compared with. |
| **Conclusion** | What the reviewer says at the end: *ready*; *ready after* certain findings; *not yet*. Of several reviewers the strictest holds. |
| **Condition** | A finding that the conclusion names as one to be dealt with first. |
| **Gap** | What the reviewer says it did not check. |
| **Going on from** | A later review that looks at what came since, and at the findings of the one before. |
| **Trials** | All that a reviewer wrote or built to try something, in the review's folder or in its copy of the code. |

## How a review stands

| It is | When |
| --- | --- |
| **under way** | it began, and none of the rows below holds |
| **failed** | whoever started it, or the host, says that no reviewer came to an end; or it ended without a conclusion |
| **broken off** | its reviewer is over, by the rules for agents, and nobody ended the review within the time *silence* |
| **not known** | its record is there and cannot be read |
| **with findings** | it ended with a conclusion, and a finding of it is open |
| **settled** | it ended with a conclusion, and no finding of it is open |
| **closed** | whoever coordinates, or the person, said that nothing is to be done with it any more, or REV-11 did |

And each finding:

| It is | When | Who can say so |
| --- | --- | --- |
| **open** | it was recorded, or a later look found it still there | a reviewer |
| **mended** | the code was changed for it; named is the commit | whoever mended it, whoever coordinates, the person |
| **gone** | a later review that goes on from this one looked and did not find it any more | that reviewer |
| **put off** | it is true and is not mended now; named is where it is kept, as a ticket | whoever coordinates, the person |
| **not right** | what it says is not so; named is what shows that | whoever coordinates, the person |

All but the first are over. Whoever coordinates is, where no session does, the one that started the review.

## Rules

### What is looked at

**REV-1** A review looks at one state that does not change while it goes on, whatever was asked for: a commit, what is staged, or the files
as they are at that moment, new ones too. In git that state is written down at the beginning, and the reviewer reads it from a copy. Outside
git it is written down which files there were and what was in each; is one of them another at the end, that is said, and the review counts
for nothing that is wanted.
*Why:* a conclusion on files that changed meanwhile is one on code that never was.

**REV-2** The reviewer is given what is asked of the code, in the words of who asked; how to see the change; what the project demands of all
code; and the earlier findings that it is to look at again. It is not told that something passed, was mended or is held to be right, by whom
the code is, nor that somebody else looks at the same. What the person wants it to look at besides, it gets only after its first conclusion.
*Why:* who knows what others think finds what they found.

**REV-3** A reviewer writes only to its own review: findings, checks, gaps, its conclusion, and what it found of earlier findings. It
settles nothing, closes nothing and ends no review, and the tools refuse it that.
*Why:* today it is only asked not to.

### How it stands

**REV-4** How a review stands is worked out in one place, by the table above, and everybody who shows it or acts on it goes by that. What
others are given of it are values and not words.
*Why:* today one that broke off is running, pending, over and failed, depending on who looks, and one that failed is listed as resolved.

**REV-5** A conclusion is never changed by what becomes of the findings. Beside it stands what became of each condition. "Ready after F1"
with F1 mended is no "ready", and is shown as what it is.
*Why:* whoever reads it has to see whether a reviewer said yes, or whether somebody else did in the end.

**REV-6** A gap holds up nothing. But all gaps stand beside the conclusion wherever that is shown to whoever coordinates, and go into what
is said at a landing (CNT-10), less those of which somebody said what was done about them.
*Why:* "ready" without "but I could not run it" is another sentence.

### What becomes of findings

**REV-7** What becomes of a finding is said with a reason, always, and kept with who said it, when, and on which state of the code. What was
said before stays to be read. Did somebody else change it since the one who speaks last saw it, they are shown that first, and nothing is
written.
*Why:* whoever comes to it a month later has only that.

**REV-8** Who wrote the code can say that a finding was mended, and no more. To put it off or to call it not right is for whoever
coordinates, in its own name, or for the person. Did one of these write the code itself, another look is needed for a condition, as for one
that was mended. What was put off is shown with the piece, with the plan and at the landing, for as long as the ticket is open that it went
into.
*Why:* a writer who releases themselves from what the reviewer asked is what a review is there to prevent. And to put off is often right, if
it is seen.

**REV-9** A review that goes on from another writes what it found to the findings of that one: gone, still there, or that it could not tell.
What is still there is open again, where it was, and is no new finding. It is for the program to see to that, and not for the reviewer to
remember. To whom a finding is shown, it is shown with all looks at it.
*Why:* today the first review says mended for ever, and the second has the same as a new one, or has it nowhere.

**REV-10** Two reviews of the same state that do not know of each other can find the same. Does whoever coordinates say that two findings
are one, what becomes of the one holds for both.
*Why:* to settle it twice is how one of them stays open.

### What stays

**REV-11** A review is closed by whoever coordinates or the person, once it is settled, failed or broken off. foreman closes it by itself
once it is settled and its piece has landed or was dropped. What was still open then goes on being open: it is named to whoever coordinates,
who mends it, puts it off or calls it not right. It can be opened again.
*Why:* 105 of 109 were closed by hand until now. That is work without a decision in it.

**REV-12** Reviews of all worktrees of a repository stand in one place, in the main checkout, and git does not see them. A folder that goes
takes none along.
*Why:* a finding can outlive the folder in which it was found.

**REV-13** Of a closed review the brief, the findings with all that became of them, the checks, the gaps, the conclusion, the costs, the
change and the report stay. The trials and the copy of the code go when it is closed, and what the reviewer wrote of them in the finding
stays. Before that the builds in the copy go as soon as the review is over. Who wants to keep a trial says so before it is closed. What
cannot be deleted is named with its size, and is tried again when the next review begins.
*Why:* 109 reviews hold 42 GB, and nearly all of that is what was built for trials in closed ones. What is read later is the finding.

**REV-14** A review that cannot be read is named as one that cannot be read, with its file, wherever reviews are counted or shown, and its
piece has no done review by it.
*Why:* one that is left out without a word looks like one that never was.

### Who may, and what it costs

**REV-15** A session begins a review by itself only where the person's own settings allow it, and with the models and efforts named there; a
project can only take away from that. Kept is what each review cost: each agent of it, by model, and what is not known of it.
*Why:* it is what costs most, and whoever decides on the next one has to see that.

## What the programs cannot do

- Keep a reviewer from writing elsewhere with its shell. It is asked not to, and what its copy and the worktree looked like before and after
  is compared.
- Know whether a gap matters.

## Not proven yet

- That the files as they are can always be written down as a state without touching what is staged, also with submodules and very large
  files.
- That the host tells of the end of each reviewer, also where the chat is closed meanwhile.
- Whether the copy of the code can be deleted on Windows while a program of the reviewer still holds it.
