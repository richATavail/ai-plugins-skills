# Foreman: jobs on another computer

Proposed on 2026-12-28 and approved the same day. The person asked for the
design on Q-ZR9C of the ledger.

## Why

`--on windows` only takes turns today. The rest is done by scripts that the
agents of wovenspec write anew for each piece: they compare lists of files,
pack what changed, copy it over, check it, start a program that outlives the
connection, ask every minute whether it is still there, and fetch the logs.
The runs take from 5 minutes to 2 hours. foreman shows nothing of them but that
they run, `k` stops the script on the Mac and not the work on the PC, and each
script is one more thing for an orchestrator to keep in mind.

## What the person sees

```
Jobs  windows  tests of W-09     1 h 04 min of about 1 h 10   9.1 of 32 GB
      this Mac quick W-11        2 min of about 3             4.0 of 48 GB
```

- A job on the PC stands on the board like any other: time, memory, cores, its
  last lines, its log. `k` stops it with all that it started.
- The PC has a line of its own on capacity: what is free there, or since when
  it does not answer.
- An agent writes `foreman run --on windows --piece W-09 --as system -- <command>`
  and nothing else. The code is brought over, and the result counts for exactly
  that code.

## Ways to do it

1. **foreman on both, over SSH** (recommended). The one there judges room,
   limits and stopping as it does here, since only it can see that computer.
2. The Mac alone, with commands over SSH. Nothing to install there, but memory,
   limits and stopping would have to be written a second time in PowerShell.
3. A Claude session there. For work that needs judgment; it costs usage, is
   less predictable, and raises who may approve what. Perhaps later, on top.

## How it works

- **Setting up:** `foreman computer add windows winbox` in a terminal. It looks
  whether SSH answers without a password, says what it would put there and
  where (foreman's program and one folder for its work), and does so after a
  yes. `foreman computer remove` takes it away again. Updates of the program go
  over by themselves, checked against the sums of the release.
- **The code:** foreman knows the exact files by a git tree, also those not
  committed. It sends that tree with git over SSH, as a commit without a past,
  so only what changed goes over and no history does. The PC has one folder for
  each project, kept between runs so that builds stay warm. What git does not
  know is not sent, and foreman says so.
- **Running:** the foreman there starts the job on its own, as in H. The Mac
  asks it how things stand every few seconds while somebody looks, else every
  minute, and fetches the log's end; all of it when the job is over.
- **When the connection drops, or the Mac sleeps:** the job goes on, up to its
  own limits of time and memory, which are kept there. The board says "no answer
  since 14:10". A stop asked for meanwhile is carried out once it answers.
- **Files a job leaves**, such as reports: `--bring <path>` fetches them.

## Security

- No port, no service, no key or password of foreman's own: only the SSH that is
  there. Its check of the other computer's identity is never turned off.
- A computer is named only in the person's `~/.claude/foreman.toml`. A project's
  file that names one is not listened to, and an agent cannot add one: adding
  asks on a terminal.
- What comes back is data: numbers are checked, text is shown as plain text, and
  a commit sent over is never fetched back.
- The program there is written only by `computer add` and by updates, and its sum
  is compared before each job.
- **What it does not protect from:** an agent that may run commands here can run
  them there, which with SSH set up it can today. Who wants less has the key
  allow nothing but foreman on the PC; the README says how. Commands still run
  there as that user.

## Tried on 2026-12-28

On the Windows PC, with the person's yes (D-WRWB), in a temporary folder:

1. **A job that runs on its own goes on when the connection is cut**, with all
   it started. The SSH on the Mac was killed for that, not ended.
2. **A later connection stops it.** The command and the two it had started were
   gone within half a second, and foreman's own processes with them.
3. **Git sends the files without their past.** 2,000 files of 5 KB took 1.9 s,
   and again with one changed 2.7 s; most of that is the connection. The tree
   there is the one here, a changed file that was not committed included. One
   that git does not know was not sent. Checking them out took 3 s.

What the trial changes in the design:

- A job is always started there on its own. One that was only waiting in line,
  with its starter tied to the connection, stayed there too after the cut and
  ran when its turn came, with nobody told.
- `foreman stop` asks which Claude session wants it, and there is none on the
  other computer. The foreman there gets a word of its own for the one here.
- Git for Windows has only `git` on its path, so it is asked for as
  `git receive-pack`.

## Built on 2026-12-29

Running, stopping, `computer add` and `remove`, updates and `--bring`, tried on
the Windows PC (D-1NEK). What came out otherwise than designed:

- **Windows' SSH ends all that was started from it when the connection is cut**
  while its command still runs, however detached. The first trial did not show
  it, as its command had ended before. The runner there is now started by
  Windows itself (WMI), and outlives the cut.
- One connection stays open for as long as a job runs, in place of one for each
  question. It costs a job about 7 seconds in all.
- The foreman there has all it does in the folder of its program, and nothing in
  that of the person: neither their record nor their settings are read.
- What `--bring` fetches goes beside the log, and not into the project: nothing
  from there is to overwrite anything here.
- When foreman here is gone, as after a restart, the next use of it has another
  runner ask after the job.

## Order

This design settled, then H, on which it builds, then this in two steps: running and stopping first, then `computer add` and updates.
A Mac or Linux computer would work the same way, but only Windows is tried.
