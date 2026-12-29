# Foreman: jobs on another computer

Proposed on 2026-12-28; not approved yet. The person asked for the design on
Q-ZR9C of the ledger. Nothing of it is built before they approve it.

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

## To be tried first

None of these is known, and the first two could change the design. All need the
PC, and so the person's yes:

1. Does a job started over SSH on Windows go on when the connection is cut?
2. Does the foreman there stop it, with everything it started, on a later
   connection?
3. Does git send a tree without a past, and how long does a second time take?

## Order

The trial, then this design settled, then H, on which it builds, then this in
two steps: running and stopping first, then `computer add` and updates.
A Mac or Linux computer would work the same way, but only Windows is tried.
