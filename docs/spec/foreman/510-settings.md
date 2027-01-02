# Settings

Draft, planned. Files, view and the help for writing them are there in part; one description for each setting, and the window, are not
built, and the person has not said yes to it. This is a part of [foreman's specification](README.md).

It covers where settings stand, whose each is, how somebody finds out what holds, and how they are changed. What a project may set is said
by each part for its subject, and what it may set by itself in [Capabilities](030-capabilities.md) (CAP-9).

## The idea

1. **A file is the truth.** What is set stands in a text file that can be read, copied and changed by hand, also by SSH. A view and a window
   write the same files.
2. **Each setting is described once**, in the code. The view, the window, the documentation, the check of a file and what an agent reads are
   all made from that.
3. **It can always be seen what holds, and why:** which value, from which file, which line.
4. **Without any file foreman works.** Nothing that costs money or reaches others is on then.

## The files

| File | For | Counts |
| --- | --- | --- |
| **the person's** | all projects, and with a section for one project that one | as it stands, but for what SET-8 holds back |
| **the project's** | everybody who works on it; it is in git | as CAP-9 and CAP-10 say |
| **the project's on this computer** | this person in this project; it is not in git | as the person's |

## Rules

### What a setting is

**SET-1** The description of a setting says: its name; what it does, in a sentence for the person; which values it can have, and in which
unit; what holds if it is not set; in which of the files it can stand, and whether from the project's it counts at once; from when a change
holds; since which version it is there; and which rule of this specification it belongs to. A setting without one fails the build.
*Why:* what is written in four places by hand is soon wrong in three.

**SET-2** A setting is either a **bound** or a **choice**. Of a choice, as a model or a color, the nearest holds: the project's on this
computer, then the person's for this project, then the person's for all, then the project's, then what comes along. Of a bound, as an
amount, a limit or a number of places, the same holds within what is the person's: what they wrote for one project goes before what they
wrote for all. But what is said for all projects together, as one budget for everything, holds besides, whatever is said for one. Against
the person's the project's file can only make a bound stricter by itself. Which of the two a setting is, its description says.
*Why:* whoever writes two places for one project means two there. But a project that somebody cloned must not lift a limit.

**SET-3** Where the project's file wants more than the person's own or what comes along allows, that waits for the person's yes, and is
shown as waiting (CAP-9). Their yes stands in their own file, for that project, and holds then by SET-2.
*Why:* the project's file comes with its code. And a yes that changes nothing would be none.

### To read them

**SET-4** foreman shows for each setting what holds, which file and line it comes from, and what the other files say that does not hold.
That also goes for what it worked out itself, as how many cores there are. An agent can read the same, but for what stands for other
projects, and for what the description marks as private.
*Why:* most questions on settings are "why does it not do what I wrote?".

**SET-5** Is there a mistake in a file, it is named with file, line, and what would be right; the person gets a line, and it is a warning
until it is mended. What held before goes on holding for that setting, and the rest of the file counts. Did nothing hold before, this holds:
for a choice what comes along; for what gives somebody a right, ROL-18; for a bound, nothing for which it is meant begins until it is
mended. A name that foreman does not know is said, with the nearest that it knows, and never passed over. Does it come from a newer foreman,
that is said.
*Why:* a setting that was spelled wrong looks to the person as if it held. With a limit on costs they find out from the bill.

**SET-6** A change holds for all that begins after it. What is at work goes on by what held when it began, unless the description says
otherwise, as for the bounds of what may begin. No restart is needed, and where one is, as for what the host reads only at its start, that
is said at once.
*Why:* nobody knows else whether the change is there yet.

### To change them

**SET-7** foreman writes into a file only what the person confirmed, after they saw the lines as they will stand there. They confirm it in a
view, a window or a terminal, or with a clear yes to a decision that holds these lines (WRD-7), so also by phone. All else in the file stays
as it is: comments, order, and what foreman does not know. Was the file changed since they saw it, nothing is written, and they see it anew.
*Why:* it is the person's file. foreman only holds the pen.

**SET-8** An agent can put a change of settings to the person: as lines, with what they mean, and from which value to which. It counts once
the person confirmed it by SET-7. What an agent writes into a file by hand foreman cannot prevent. Was the person's own file, or the
project's on this computer, changed and foreman did not write it, that is a warning with what is different, until the person has said of it
"that was me" or "put it back", by a key or a typed line. Until then what is new in it and gives a right, or loosens a bound, does not hold.
*Why:* to ask Claude is the easiest way to set something up. But the same way must not lead to more rights unseen.

**SET-9** Gets a setting another name, or is one split or taken away, the old name goes on working for 180 days at least. foreman says so
once, names the new one, and offers to write it. Nothing in the file is changed by an update.
*Why:* who comes back after three months wants to work, and not to read what was renamed.

**SET-10** What is new and costs usage, reaches others, starts something by itself, or deletes, is off until the person switched it on. No
key and no password stands in a file of settings. Where one is needed, the file names where foreman finds it: a place of the system made for
that, or an environment variable.
*Why:* an update must surprise nobody with a bill. And files of settings get copied, shown and pushed.

### The window

**SET-11** For settings, roles and workflows there is a window besides, as a program of its own, which is fetched when somebody first opens
it. It always has the version of the foreman whose files it writes: after an update it is fetched anew as it is opened, and one of another
version writes nothing. It is made from the descriptions of SET-1 and writes by SET-7. All that it can do can also be done by hand in the
files, and nothing of the daily work needs it. It answers no decisions, and shows no work.
*Why:* these are screens that are rarely used and have much to show. But who works by SSH, or from the phone through Claude, must not miss
anything.

**SET-12** The window draws a workflow as steps with the ways between them, and a role as a list of what it may do, by groups. It shows
beside that what follows: what a role cannot do, what foreman cannot refuse it (CAP-13), which questions go to nobody (ROL-3), and what of
it waits for the person's yes. A mistake is shown before it is written.
*Why:* in a file each line can be right and the whole wrong.

## How each rule is held

| How | Rules |
| --- | --- |
| **Refused** | SET-1, by the build; SET-2, 3, 5 to 7, 9 to 12 |
| **Seen** | SET-4; SET-8, that a file was changed by another hand, and not by whose |
| **Told** | that no agent writes into the person's files |

## What it would change elsewhere

- [Capabilities](030-capabilities.md): by CAP-9 what stands in the person's own file counts as it stands; by SET-8 what gives a right or
  loosens a bound there, and was not written by foreman, counts once the person said that it was them. The same goes for the project's file
  on this computer, and for what [Whose words count](310-whose-words.md) says of the person's own file. The table of CAP-9 would be made
  from the descriptions.
- [Who is told what](330-who-is-told.md): that the person's own file was changed by another hand is a new fact: a line for the person, and a
  warning until they said what it was. So is a mistake in the settings (number 24), which is there already.

## To decide

1. **How the files come together** (SET-2). Proposed is to tell bounds and choices apart. Simpler to explain would be "the nearest always
   holds", and then a project's file could lift a limit that comes along.
2. **Whether a change by hand has to be confirmed** (SET-8). Proposed is yes, for what gives a right or loosens a bound. It costs the person
   one key each time that they edit the file themselves. Without it, an agent that can write files can give itself any right.
3. **Which way the window is made.** The person named egui. To try first: its size, whether it starts from a terminal and from Zed on all
   three systems, and whether it runs without a graphics card.

## Not proven yet

- Whether comments and order can be kept in every case when a section is written anew.
