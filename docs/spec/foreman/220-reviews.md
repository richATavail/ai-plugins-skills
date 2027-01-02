# Reviews

Draft. This is a part of [foreman's specification](README.md). It says what must hold, not how the programs do it. Where a program does
otherwise, the program is wrong until the rule is changed. It is a part for adversarial-review, which makes the reviews, and for foreman,
which goes by them.

It covers what a review is, when it is over, what becomes of its findings, and what stays of it. When a review is done for a piece, and how
long it counts, is in [When a result counts](210-what-counts.md).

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
| **State** | The code as it was at one moment, all of it, as in [When a result counts](210-what-counts.md), and what it is compared with. |
| **Conclusion** | What the reviewer says at the end: *ready*; *ready after* certain findings; *not yet*. Of several reviewers the strictest holds, and of several by one reviewer, as after it was given more to look at, the last; the earlier ones are kept. |
| **Condition** | A finding that the conclusion names as one to be dealt with first, and each that is reserved, whatever the conclusion is. |
| **Reserved** | A finding of which the reviewer says, with the reason, that whoever coordinates must not decide alone to go on without its mend. |
| **Gap** | What the reviewer says it did not check. |
| **Going on from** | A later review that looks at what came since, and again at every finding of the one before, and of those that that one goes on from, which no look found gone. |
| **Trials** | All that a reviewer wrote or built to try something, in the review's folder or in its copy of the code. |

## How a review stands

Four things are said of a review, each for itself, and none of them stands for another:

| | It is | When |
| --- | --- | --- |
| **The look** | **under way** | one of its reviewers has come to no conclusion and is not over, by the rules for agents |
| | **whole** | each reviewer came to a conclusion, and each file was read by one of them |
| | **incomplete** | neither of these; named is what is missing, which is everything where no reviewer came to a conclusion |
| | **not known** | its record is there and cannot be read |
| **The conclusion** | *ready*, *ready after*, *not yet* | the look is whole. Else it has none, and what single reviewers said stands as theirs |
| **Its findings** | **open**, or **none open** | one of them is open, or none is |
| **Closed** | yes, or no | nothing more is to be done with it, and what it need not keep is gone (REV-11, REV-13) |

Nobody has to end a review: it is over when its reviewers are. Does another reviewer look at what an incomplete one lacks, it is under way
again until that one is over.

And each finding:

| It is | When | Who can say so |
| --- | --- | --- |
| **open** | it was recorded; or a later look found it still there; or somebody says that it is not over after all, as where a mend was lost in a merge | a reviewer, whoever coordinates, the person |
| **mended** | the code was changed for it; named is the state with the change, by its commit where there is one. Is the own change there the same as the one that was reviewed, it is refused: nothing was mended in this piece, so it is put off or not right. A reserved one counts as open until it is gone (REV-17) | whoever mended it, whoever coordinates, the person |
| **gone** | a later review that goes on from this one looked at it and did not find it any more | that reviewer |
| **put off** | it is true and is not mended now; named is where it is kept, as a ticket | the person, and whoever may (`finding.put-off`) and whose own work it is not (CAP-4); where it is reserved, as REV-17 says |
| **not right** | what it says is not so; named is what shows that | the person, and whoever may (`finding.not-right`) and whose own work it is not (CAP-4); where it is reserved, as REV-17 says |
| **without its code** | its piece was dropped | foreman, as the piece is dropped |

All but the first are over. Who coordinates is said in [Folders and steps](120-folders-and-steps.md). Of a review for no piece it is the
session that started it, or the one that took its work over; is that one over or unheard, it is the person.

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

**REV-3** A reviewer writes only to its own review: findings, checks, gaps, its conclusion, and what it found of earlier findings. Until its
look is over it can correct what it wrote, and what stood there before is kept. It settles nothing, closes nothing and ends no review, and
the tools refuse it that.
*Why:* today it is only asked not to.

### How it stands

**REV-4** How a review stands is worked out in one place, by the table above, and everybody who shows it or acts on it goes by that. What
others are given of it are values and not words.
*Why:* today one that broke off is running, pending, over and failed, depending on who looks, and one that failed is listed as resolved.

**REV-5** A conclusion is never changed by what becomes of the findings. Beside it stands what became of each condition. "Ready after F1"
with F1 mended is no "ready", and is shown as what it is.
*Why:* whoever reads it has to see whether a reviewer said yes, or whether somebody else did in the end.

**REV-6** A gap holds up nothing. But all gaps stand beside the conclusion wherever that is shown to whoever coordinates, and are said at a
landing (CNT-10), less those of which whoever coordinates said, with a reason, what was done about them. That is kept as for a finding.
*Why:* "ready" without "but I could not run it" is another sentence.

### What becomes of findings

**REV-7** What becomes of a finding is said with a reason, always, and kept with who said it, when, and on which state of the code. What was
said before stays to be read. Did somebody else change it since the one who speaks last saw it, they are shown that first, and nothing is
written.
*Why:* whoever comes to it a month later has only that.

**REV-8** Who wrote the code can say that a finding was mended, or record that they hold it or the brief to be wrong, and no more. The
second leaves it open, and is a yes to question 5 of [Deciding on events](040-deciding-on-events.md). To put it off or to call it not right
is for those whom the table above names, in their own name. An agent or a worker that worked on the piece can do neither. A session that
does it for a condition says with it that it did not write that code itself; did it, it leaves this to the person. What was put off is shown
with the piece and with the plan for as long as the ticket is open that it went into, and is said at the landing (CNT-10). While a condition
is open, the same holds for whoever wants to hold the review good or to leave it out (STP-6).
*Why:* a writer who releases themselves from what the reviewer asked is what a review is there to prevent. And to put off is often right, if
it is seen.

**REV-17** The reviewer alone says whether a finding is reserved, by its own judgment, as a mark with a reason and not in the words of the
finding; its brief tells it of the mark. Whoever coordinates can have it mended like any other; but it is over by that only once a review
that goes on from the one that found it says that it is gone, and is open until then. Could that review not tell, it is not mended again by
itself, but goes to the one who may decide on it. To put it off, to call it not right, or to hold the review good or leave it out while it
is open, is for somebody who may (`finding.reserved`), whose own work it is not, and who does not take the events of that piece (CAP-4);
else for the person. Who takes them is whoever decides on them at that time, also where that is the lead, since no coordinator is switched
on, or since it has the piece in its own hands (ESC-14). They can always leave it to the person. It decides with the finding and the reason
in the reviewer's words before it, and gives its own reason. To the person it is put as a decision in the ledger with all of that, and their
answer binds (WRD-5): it needs a clear yes, and without one, also where the decision was dropped or the ledger is off, the finding stays
open. Is there no lead, it is for the person. What they decided is kept with the finding. Where two findings are one (REV-10), the mark
holds for both, and it stays when the finding is looked at again. While it is open, the piece is not joined (ESC-10). Was it joined all the
same, as in a shell, it is a warning until it is over. A project can keep it for the person alone, by giving `finding.reserved` to no role.
*Why:* whoever coordinates wants to get on. Where the reviewer thinks that much depends on it, somebody decides who does not.

**REV-9** A review that goes on from others writes what it found to the findings of those, once its look is whole: gone, still there, or
that it could not tell. That is said of the state that it looked at. Was something said of a finding for a later state meanwhile, as that it
was mended, that holds, and the answer stands beside it. Else this follows, and nothing else:

| It was | gone | still there | could not tell, or said nothing |
| --- | --- | --- | --- |
| mended | gone | open again, and no new finding | a condition: open again. Any other: as it was |
| gone | gone | open again | gone |
| put off, or not right | gone | as it was; that it is still there stands beside it | as it was |
| open | gone | open | open |

It is for the program to see to that, and not for the reviewer to remember. To whom a finding is shown, it is shown with all looks at it.
*Why:* today the first review says mended for ever, and the second has the same as a new one, or has it nowhere.

**REV-10** Two reviews that do not know of each other can find the same. Whoever may (`finding.not-right`) can say that two findings are
one, with a reason. From then on they stand alike: open if one of them was open at that moment, else as the one of which something was said
last; and what is said of one later holds for both. Is that taken back, each goes on from how both stand at that moment.
*Why:* to settle it twice is how one of them stays open.

### What stays

**REV-11** A review is closed by whoever coordinates or by the person, unless its look is under way or a finding of it is open. foreman
closes it by itself when neither is so and its piece has landed or was dropped, or, where it is for no piece, when nothing was said of it
for 30 days. Is a finding of a closed one open again, the review is closed no more. An open finding does not go with a piece that lands: it
is named to whoever coordinates, who mends it, puts it off or calls it not right, as far as it may (REV-17).
*Why:* 105 of 109 were closed by hand until now. That is work without a decision in it.

**REV-12** Reviews of all worktrees of a repository stand in one place, and git does not see them: in the main checkout, and where there is
none, beside the repository's own files. Where there is no git they stand in the folder that was reviewed. A worktree that goes takes none
along.
*Why:* a finding can outlive the folder in which it was found.

**REV-13** Of a closed review the brief, the findings with all that became of them, the checks, the gaps, the conclusion, the costs, the
change and the report stay. The trials and the copy of the code go when it is closed, and what the reviewer wrote of them in the finding
stays. Before that the builds in the copy go as soon as the look is over. Who wants to keep a trial says so before it is closed. What cannot
be deleted is named with its size, and is tried again when the next review begins.
*Why:* 107 closed reviews held 57 GB, and all but 20 MB of that was what was built for trials. What is read later is the finding.

**REV-14** A review that cannot be read is named as such, with its file, wherever reviews are counted or shown. Nobody knows then whether
one of its findings is open. So the review of its piece is not known, whatever others say, until somebody who may (`result.hold`) says with
a reason that this one is not to count. That is kept with the piece, and the review goes on being shown as one that cannot be read.
*Why:* one that is left out without a word looks like one that never was.

**REV-16** What older programs kept goes on counting. Reviews that lie in a worktree are read there, and are brought to the one place at the
next look, or at the latest before the worktree goes. Was a finding put off without a name or a ticket, it stays so, and both are shown as
not known. Reviews that were closed before keep of their trials as much as any other closed one: nothing.
*Why:* an open finding must not get lost by the rule that is to keep it.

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
