# Foreman: what this computer is busy with

Proposed and approved on 2026-12-29 (D-9E1Z). D-B8GN of the ledger settled that the
page is for the person only, and that a job also waits while the computer really
is full. A session hears that its job waits for memory or cores that other
programs use, and what its job needs: never how much the others hold, who they
are, nor a second figure from which that follows.

## Why

Several Claude sessions run at once, in several projects, and each starts builds
and servers. When the Mac gets slow, nothing says which of them it is. And
foreman gives out room by what its own jobs asked for: a build that was started
without it, or a virtual machine, is not counted, so a job may start on a
computer that is full.

## What the person sees

`m`, in foreman's view, from every screen of it:

```
This computer                                              as of 00:21:40
Memory  ██████████████░░░░░░░░░░  58 of 96 GB    38 GB free
Cores   ███████░░░░░░░░░░░░░░░░░  3.4 of 12

Claude sessions                                    memory   cores
▸ wovenspec       code-spec-changes      idle      3.7 GB     0.1
  wovenspec       a chat in Zed          idle      1.6 GB     0.1
  plugins-skills  Dec 26                 working   1.2 GB     1.3

foreman's jobs
  wovenspec       tests of W-09          12 min    9.1 GB     5.8

Everything else
  Docker                                           8.2 GB     0.2
  foreman         view, since Dec 27               2.0 GB     0.0
  183 more programs                               21.4 GB     0.9
```

- A session counts with all that it started, but not with foreman's jobs, which
  stand by themselves. Nothing is counted twice.
- The largest come first in each box. Enter opens the programs of a line, with
  their process numbers. On a job, Enter opens its log and `k` stops it, as on
  the board.
- **Nothing else can be stopped there.** To end a session or another program
  stays with the person, in its own window.
- "Everything else" names the five largest programs and sums up the rest. Of
  programs that belong to another user, the system may not say everything; the
  page then says how many it could not read.
- Memory is what the Activity Monitor calls memory. Cores are the average of the
  last seconds. The page looks every two seconds, and only while it is open.

## What sessions hear

Nothing of the page. No tool, state page, task of an agent or command of
foreman's prints it, and it is not written to the record. A session whose job
waits reads:

> waits for memory that other programs hold: needs 6 GB

The need is the figure that the rule below really waits for, so of a guess, or
of a job that takes all cores, it may be less than what the job takes.
Where foreman only guesses at the need, the line says so, and what it guesses.

It never says how much the others hold or who they are, nor a second figure from
which that follows. So what is kept for foreman's own jobs at work is left out:
with the need it would tell a session how much the others hold at least.

This keeps projects from being mixed up. It is not a lock: an agent that may run
commands can ask the system for its processes, today as well.

## When a job starts

Today: when it fits beside foreman's other jobs. New, on top of it:

- **Memory:** what is really free has to hold what the job needs, what running
  jobs still expect to grow by, and a reserve of one twelfth of the memory, the
  mark at which foreman already ends a job to save the computer.
- **Cores:** what others than foreman's jobs used on average over the last 15
  seconds counts as taken. A short peak holds nobody up. A job whose cores nobody
  knows does not wait for them, as today.
- **Three things that building it showed.** Others' use of the cores counts in whole
  cores, and no job waits for more than three quarters of all to be free: something
  always runs, and one that wants all would always wait. Where foreman only guesses
  that a job needs 8 GB, the guess counts for an eighth of the memory at most, or
  each new command would wait on a small computer. And what is free is on a Mac all
  but what the Activity Monitor calls used; the library's own number has memory in
  it that programs are using.
- **It starts anyway after 10 minutes** if it is only the use by others that
  holds it up, and its first lines say so. Otherwise a program that is always
  there would hold up all work. The guards of today go on watching it.
- Waiting for room among foreman's own jobs stays as it is, without that end.
- A job that waits for others' use lets those behind it go ahead if they fit.

In `~/.claude/foreman.toml` only, as the computer is the person's:

```toml
[machine]
wait_minutes = 10     # how long a job waits for what others use; 0 for not at all
```

## How a program is matched to a session

Claude Code keeps a file per running session in `~/.claude/sessions`, with the
process number, when that process started, the folder, the name, and whether it
is working. A program belongs to the nearest session among those that started it.

Tried on 2026-12-29: five sessions ran on this Mac, all five were found, also the
two in Zed that foreman's record does not know.

- The file is not documented, so it may change. Without it the page finds
  sessions by the program's name and shows their folder, and says that names are
  missing. Only the files ending in `.json` are read; the keys beside them never.
- A number is given anew by the system, so the start has to match as well.
- What a session started and left running after it ended belongs to nobody, and
  stands under "Everything else".

## Ways to do it

1. **Measure while the page is open** (recommended). Costs nothing otherwise,
   and nothing about other projects is stored.
2. Measure all the time and keep a history. It could answer "what was it at
   three o'clock", but foreman would need a program that always runs, and would
   store what every project does.
3. Only a line on the board with memory and cores in use. Small, but does not say
   who uses them, which was the question.

## Not in it

Stopping or pausing sessions, limits for what sessions start without foreman, a
history, graphics cards, disk and network, and the second computer, which gets
its own line on capacity with that design.

## How it is checked

- The rule for starting is tried with made-up numbers: full, almost full, a short
  peak, 10 minutes over, 0 minutes, several that wait.
- Matching is tried with made-up processes and files: a number given anew, a
  session within a session, a job, a file that cannot be read.
- A test looks through all that sessions and agents get for the name of another
  project, while one there fills the computer.
- By hand on this Mac against the Activity Monitor. On Windows and Linux the
  tests run; trying the page by hand on the PC is asked about first.
