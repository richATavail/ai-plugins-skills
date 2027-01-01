# foreman: a plugin for orchestrating agents

Status: approved by the person, 2026-12-26 (D-4EFF).

## Intent

A Claude session that coordinates many agents over days (the *orchestrator*) needs to know
where every piece of work stands, and so does the person it works for. That knowledge lies in
git, the tracker, the reviews, the ledger, and above all in the orchestrator's own context,
which is emptied at every compaction.

`foreman` keeps a record on disk of the work under way. The orchestrator reads it instead of
remembering, the person sees it without asking, and what can be measured is measured rather
than reported.

One orchestrator was looked at closely: the wovenspec session that began on December 8, 2026.
Over 18 days:

| Seen | Figure |
|---|---|
| Compactions | 42, of which 34 came by themselves, at about 550,000 tokens |
| Agents started | 629 |
| Wake-ups that said only that an agent waits on its own background work | about 1,420 of 1,820 |
| Shell commands | 5,219 |

It also kept its handoff notes and a status table by hand, was asked by the person whether the
table was current, and had a test run take all 96 GB of the computer's memory.

## Goals

- The person sees what has landed, what is committed and what is in development, at any time,
  without costing the orchestrator time, focus or context.
- After a compaction the orchestrator goes on from one call: what runs, what waits on what,
  what it is to do next, and what the person approved, in its exact scope.
- The orchestrator knows the size of its context, and compacts itself, with its own message,
  at a moment it chooses.
- Builds and full checks take turns on the computer, and none can take it down.
- A result is never taken for one of other code than it ran on.
- The orchestrator is woken for news only.
- What is done leaves the orchestrator's page by itself, and the person's view when the person
  says so. Neither grows with the length of the work, and the person can bring a finished piece
  back before both.

## Non-goals of the first version

- **Refusing to let work land.** What is missing or older is shown. Whether landing is to be refused
  is decided after the trial (see Later).
- **Rules and a config screen.** The few settings are in a text file.
- **Starting agents, or choosing what they do.** The orchestrator does.
- Agents other than Claude.
- A pane beside the chat. The person's view is the one in the terminal.
- Costs for each piece, fixed forms for hand-ins, naming the checks that a change needs.

## Anti-goals

It has failed, even if all of it works, when:

- the orchestrator writes things down for the display's sake, or ticks steps by hand;
- it becomes a second place for decisions, tickets or findings;
- its tools' answers are long, or grow with what has been done;
- anything in it approves on the person's behalf, or passes off an agent's word as theirs;
- the ledger or the review plugin has to know of it.

## Approaches

1. **A plugin of its own, which reads the other two** (chosen by the person, D-VMHH). It is
   made as they are: a program that keeps the record and draws the terminal view, and a thin
   Claude Code plugin around it. The ledger and the review plugin each gain a command that
   prints what they hold. Each works alone, and a link that is off hides only its part. The
   price is a third view, and a release of each of the two.
2. One app for all three, with a tab for each. One window and one set of keys, but two
   released programs have to be merged before anything new works, and whoever wants the
   ledger alone gets everything.
3. The ledger grows into it. The quickest start, but the ledger would have to know of
   orchestration, which the person ruled out.

## What was tried

In test sessions of Claude Code 2.1.358 on macOS, with a throwaway plugin (2026-12-26):

- A session read its size, asked for a compaction with its own message, was compacted when its
  turn ended, was prompted by the plugin, and went on with what it had said came next.
- A plugin's `agent.report` hook that answers `consumed` kept the notice of a waiting agent
  from its parent, three times of three. The agent's real report came each time.

- **No final report is lost** while the empty notice is held back: an agent that ends as usual, one that waits
  once or twice, one whose background command is killed, and one that reports while a command of its still runs. One
  that is stopped with `TaskStop` hands in nothing; who stopped it has the answer of that call.
- **The page reaches the model within the same turn after a compaction that comes by itself,** in six sessions of six, by
  each of three ways: as a message added to what `session.compact` gives, with the next tool result, and as a
  prompt sent into the running turn. The first is used, since nothing has to be remembered in between. A message
  without `toolUses` is dropped, without a word.

Not tried: a compaction of a large session, one that uses a summary made ahead of time (`precompute`, which was not
seen), and anything on Windows.

## Words

| Word | Means |
|---|---|
| Piece | One unit of work, with a branch and usually a worktree of its own |
| Wave | Several pieces that are checked in full and landed together. A piece may be in none |
| Job | One command run by the runner |
| Result | What a job or a review found, with the exact code it was about |
| Follow-up | Something to do once something else has happened |

## The program

It is written in Rust, for macOS, Windows and Linux, each for ARM and for Intel or AMD. The plugin
carries a build for each, in a zip from a GitHub release, as the other two do. It is a crate of its
own, `foreman/`, at the top of the repository; the plugin is in `plugins/claude-code/foreman/`. What
it has in common with the other two is copied and may then differ, as between those.

What differs between systems is mostly the runner: following and ending what a job started, and
measuring its memory. Each system has its own tests for that.

## The record

One SQLite database, `~/.claude/foreman/foreman.db`, for all projects, written by the program
alone. The plugin sends it jobs as JSON and gets JSON back, as `adversarial-review`'s does; it
holds no rules of its own. A project is a repository with all its worktrees, by the path of its
main checkout.

**What the orchestrator says:**

| Of | Fields |
|---|---|
| Piece | Name, kind, worktree, branch; tickets, wave and specification sections where there are any; the steps left out, each with a reason; the decisions that hold it up, by ID; its place in the order of work; files to read, such as its brief, plan and rulings |
| Wave | Name, branch, and its worktree where it has one |
| Follow-up | What to do; when it is due: at once, or once a piece or wave has landed, or a decision is answered |
| Standing approval | The ID of a decision in the ledger, such as leave to merge in this program of work |
| Note | A line for the person, on a piece or on the project. Never needed |

A piece can be started on a branch that has history already. It then began where the branch left
the main one.

A decision in the ledger says nothing of the piece it is about, so the orchestrator names it when
it has a piece wait. One it did not name is shown under what waits on the person, with
"holds: not said".

**What is seen, and never asked for:**

| Fact | From |
|---|---|
| Commits, changed files, how far behind the main branch, landed or not | git |
| Agents: which piece, model, since when, last sign of life, how it ended | Claude Code's events |
| Jobs and their results | The runner |
| Reviews: at work, conclusion, open findings, cost, the exact code | `adversarial-review` |
| Decisions: open, answered, and by whom | `ledger-pane` |
| Tickets' titles and status | `bd`, run in the main checkout |

An agent belongs to the piece whose ID the orchestrator put in its prompt; else to the one in
whose worktree it works; else to none, and is shown so.

### Where a piece stands

It is worked out each time, and nobody sets it:

- **Landed:** it has commits of its own since the one it started from, which is recorded, and all
  of them are in the main branch, by ancestry. A branch that was only brought up to date, or that
  goes on from another piece's, has none of its own yet. With changes to files that git knows, or
  an agent at work, there is more to come, and it has not landed; files that git does not know
  become a follow-up instead. The last commit seen is kept, so that a branch deleted after its
  merge has landed all the same. After a squash or a rebase git does not show it, so the
  orchestrator names the commit it landed as, and the view says that it was told.
- **Committed:** the branch has commits that are not landed, its worktree has no changes, and no
  agent works on it.
- **In development:** all else.
- **Dropped:** the orchestrator said so, with a reason.

The main branch is the one the remote names as its default, else `main`. The program never
fetches: a pull request merged on GitHub is seen once somebody has pulled.

### Kinds of work

A kind names the results that a piece of it should have. These come with the plugin, and the
settings can change them:

| Kind | Quick checks | Review | Second, blind review | Run on another system | Full checks, of its wave |
|---|---|---|---|---|---|
| `code` | yes | yes | | | yes |
| `data`: file formats, stored data | yes | yes | yes | | yes |
| `platform` | yes | yes | | yes | yes |
| `spec` | | yes | | | |
| `chore`: fully specified | yes | | | | yes |

A step is done when there is a result, and nothing else makes it so. A wave has the full checks
and the landing for all its pieces; a piece in no wave has them itself.

**Which reviews count:**

- A review of an exact state that covers the piece's whole change does the step. One of a mend
  (`--since`) carries an earlier such review on to its own state.
- One of some paths only is shown with what it covers, and does not do the step.
- One of the live files, which names no exact state, is shown as "of code not recorded", and does
  not do the step.
- The second, blind review is there when the review plugin has recorded the two as a pair.

In a project with a `wovenspec.toml`, a piece may name the sections it implements, and the view
shows them. The first version does not ask wovenspec anything.

## Results tied to exact code

A result holds the git tree of what it was about: for a job, the tracked files of the folder it ran
in, as they were when it began, committed or not; for a review, the state that the review names.

- **Any folder will do** that has the code: a worktree, or a clone of its own with a detached
  commit. What counts is that the tree is the same, and `--piece` or `--wave` says whose it is.
- **Files that git neither tracks nor ignores** are not in the tree. They are named beside the
  result, with a hash of each. If one of them has since been committed as it was, the result is
  still current.
- The tree is made through an index file of its own, so that what the person or an agent has
  staged is untouched.
- **If the files change while a job runs,** the result says so, and counts for no code.
- **A result is current** when its tree is the piece's tree now. Otherwise it is *older*, with
  the files that differ. It is never undone by itself.
- **A wave's code** is the tip of its branch, or what is in its worktree where it has one.
- **The full checks may have parts,** named with `--part`. The settings list the parts there are,
  and the step is done when each has a result that passed. Each part has a tree of its own, so
  after a mend only some need to run again, and the others read "older by 2 files".
- **What a wave holds** is read from git: a piece is in it as far as its commits are in the wave's
  branch. A commit made on a piece after that leaves the wave's results as they are, and the piece
  shows "1 commit not in the wave".
- The orchestrator may say in one line why an older result still holds. The line is shown with
  it, and lasts until the code changes again.
- Git removes a tree that nothing refers to after some weeks. The comparison then says that it
  cannot be made. The program makes no refs to prevent that.

Each result has the command, its exit code, how long it took, the most memory it held, and its
log. Logs are in `~/.claude/foreman/logs/`, compressed once the person has retired their piece (see
Retiring what is done, and bringing it back).

**When a piece lands, one line of its reviews is kept with it:** which they were, their conclusion,
the number of findings by status, the exact code, and the cost. By default a review goes with its
worktree, and the piece could then no longer show that it had one. The findings themselves stay in
the review plugin alone.

## The runner

```
foreman run --piece W-12 --as quick -- cargo nextest run -p wovenspec-core
foreman run --wave 1226-4 --as full --part docs --alone -- python3 tools/gates.py docs
foreman run --piece W-12 --as break --why "resolver without its bound" -- cargo test resolver
foreman run --piece W-12 --as break --why "each bound left out" --each faults.txt
foreman run --piece W-14 --as system --on winbox -- ssh winbox ...
```

It is a command that Claude runs in its shell, and no tool that takes a command. A tool would
run it past Claude Code's own permission rules. For the same reason the documentation says not
to allow `foreman run *` as a whole: that would allow any command after it.

`--as` is one of `build`, `quick`, `full`, `system`, `break`. All but `build` and `break` make a
result that a step can use.

**`--each <file>` runs many commands as one job,** a line for each. They have one place in line, and
each has the limits of its own. The result says how many passed, and names those that did not.

**It prints little.** One line at the end: passed or failed, how long, the log's path. A failure
also prints the log's last 40 lines.

### Taking turns

- A job says how much memory it expects (`--gb`), or that it wants the computer `--alone`. Without
  either, it is what the same command took the last time, or 8 GB. It starts when that is free.
- What there is to share is three quarters of the computer's memory, or what the person's own
  settings say: one number for all projects.
- Jobs start in the order they came, with one exception: **one may go ahead of a job that waits,
  when its own time limit ends before that one could start,** as reckoned from how long the running
  ones took the last time.
- **All projects and sessions of the computer share one line.** What is run without the runner
  is not in it, and cannot be.
- `--on <name>` takes turns for another computer by that name, and the page and the view show who
  has it. A computer that the person set up runs the job, which then takes nothing here. Under any
  other name the command runs here, waits for room and is measured like every job, and what it may
  do elsewhere is not. It covers only sessions on this computer. **Its
  result reads "code not confirmed",** unless the command prints `foreman-code: <commit or tree>`
  there, since the code on the other computer may be other than the code here.
- **A place in line outlives its agent.** If a waiting job's process ends, its place is kept for
  15 minutes for the same command of the same piece in the same worktree: another has other code.
- Claude runs a job in the background, and Claude Code wakes the agent when it ends. Nothing
  polls.
- **Reviewers build too.** Their plugin needs to know nothing of this: the person's own
  `[[building]]` lines for the project, which reach every reviewer, can name the runner.

### Limits

- **An ordinary job is measured, not held to what it expected.** To end a sound build for taking
  9 GB would only teach agents to go around the runner. It has a time limit of three hours, or
  `--minutes`.
- **All jobs together are held to what there is to share.** When they pass it, the one that is
  furthest over what it expected is ended. So no job takes the computer down, whatever it said.
- **`break` is held tightly:** 6 GB and 10 minutes, or `--gb` and `--minutes`. It is for a test that
  breaks something on purpose, and needs `--why`, which the person sees while it runs.
- **At a limit, everything the job started is ended,** its whole process group and what descends
  from it, never the first process alone. The result says which limit it was.
- **When a job is over, what it left running is ended too.** It would hold memory that nobody
  measures. Only build servers that the person names go on (`leaves_running`: `sccache`, `ccache` and
  `watchman` to begin with), and none of a `break` job.
- **The limits need no record.** While the record cannot be written, each job is still held to its
  own limit and to the whole share. When less than a twelfth of the computer's memory is left, one
  job is ended: a `break` job first, and else the one furthest over what it expected. Its runner
  claims that in the record, so that no other ends too; without the record, a `break` job is
  ended, and each other one over what it expected. A job that has printed 2 GB is ended.
- **A job starts only once it is known** to the record and to a guard, a small process that ends it if
  the runner is killed.
- **Where a `break` job was the last to run,** its worktree may still hold the fault. The piece says
  so until a job of another kind has run there or the files are as they were before.
- If the guard is gone as well, the next use of the program ends what is left. It makes sure that
  they are the same processes: by their start as well as their numbers, and by the start of the
  computer.
- A program that makes itself a service of the system escapes all this. The documentation says
  so.

## The state page

The orchestrator's tool `state` answers with one page, and the same is given to it after each
compaction, whoever caused it:

```
context 358k of 1M (36%) · 3 agents at work · nothing half done
jobs    full, wave 1226-4: running 12 min, alone · quick, W-14: waits for it
read    process/handoff/rules.md · internal-content/…/handoff.md
pieces  W-12 worktree init   in development, Opus 22 min (a1b2c3) · review older by 3 files · 1 open finding
        W-14 windows rename  in development, Opus 9 min (d4e5f6) · no review yet · has winbox
        W-11 edge table      committed · all current
due     W-09 landed: close ws-dfm8j.41 · refresh the graph
later   when 1226-4 lands: ask to install
waits   D-HVRT, holds W-12 · D-RGQ4, holds nothing
approved standing: D-9AB1 "Merge in this program without asking?" yes, by the person, Dec 8
         D-3FJ1 "A third Opus review after this mend?" yes, by the person, 20:35
flagged  W-04 store hold, by the person: "does this also cover the JVM loader?"
done     not shown: 14
```

- **`read` names the files that hold what the record does not:** the rules of the program of work,
  why things were decided, and what must not be done. They are the setting `handoff.read`. The page
  gives their paths alone.
- Pieces stand in their order of work. Each agent has its ID, to send it a message.
- `state` with a piece's ID gives all there is on it, with the files to read. `state` with
  `only: "context"` gives the size alone.
- **What is done is not on the page.** A piece leaves it once it has landed or was dropped, whether
  or not the person has acknowledged it. Only what is left to do because of it stays: its open
  follow-ups. A follow-up that is done, a result that a later one replaced and an approval that was
  used are gone from the page too.
- **Flagged work is, with the last line on the flag,** until the flag is closed.
- The orchestrator can search what is done when it chooses, with `only: "done"`: one line for each
  piece, the newest first, ten at a time, narrowed by words, a wave or a day; and one of them whole
  by its ID. Nothing prompts it to.
- **Approvals are read from the ledger.** Shown are the standing ones, those that a piece or a
  follow-up refers to and is not done with, and those answered since the last compaction. Each has
  the question and the answer in full.
- **Who gave the answer is said:**

  | Shown as | When |
  |---|---|
  | by the person | They chose or wrote it in the ledger, or picked it in Claude's question dialog |
  | recorded by Claude | Claude settled it from what was said in the chat |
  | nobody answered | The dialog closed by itself while they were away |

  Where Claude settled a decision in words of its own, the person's own words stand first. What an
  agent reports is never an approval.
- **An approval given in the chat has to be put into the ledger,** as a decision settled with the
  person's words quoted, or it is lost at the next compaction. The tools' descriptions say so.
- **An answered decision that Claude has not settled** reads "answered, not settled". It no longer
  waits on the person, but is no approval yet and makes no follow-up due, since a reply may be a
  question back. An answer that the person holds in a batch is not shown at all until it is sent.
- **A standing approval is kept word for word,** as the one exception. The ledger deletes a settled
  decision after some days (30 as shipped), and work may go on for longer. When the orchestrator
  marks a decision as standing, the program itself copies the question, the answer, who gave it and
  when; the orchestrator cannot write or change them. Only one given by the person can be marked.
  It stands until the person ends it in the view with `e`, where the standing ones are listed
  under `s`.
- **Where everything known of what a standing approval is for is done,** the page and the view say
  what that is. They never say that this is all: "W-01 to W-04" names two pieces and means more, and
  no list of words finds every such wording. Whether it is for more, only the person can say.
- With the link to the ledger off, the page says that it shows no approvals.

## Context and compaction

These, and the holding back of wake-ups, apply only in a session that orchestrates: one that has
started a piece, until it has none open, or one where the person typed `/foreman on`.

- The orchestrator is told its size when it passes 40 and 50 percent of the window, once each,
  with the next prompt that reaches it.
- **The tool `compact`** takes what the summary is to keep. The plugin compacts at the next
  moment that no turn runs, and then prompts the session with the state page.
- **It first names what looks half done:** an agent's final report after which nothing was
  recorded on its piece (no job, commit, follow-up, note or review). It then does nothing until
  called again with `anyway: true`.
- **A compaction that Claude Code or the person starts gets the state page too, at once.** Claude
  Code compacts by itself in the middle of long work, when no prompt may come for a while. So the
  page is put into the compacted conversation itself (`session.compact`), made at that moment and
  never ahead of time. This is tried first of all, since much depends on it.
- If Claude Code refuses or skips the compaction, the orchestrator is told why.

## Retiring what is done, and bringing it back

The person *retires* finished work: it leaves their view, and stays in the record. **Nothing is
deleted in the first version.**

| Finished work | Person's view | Orchestrator's state page | Orchestrator's search |
|---|---|---|---|
| Landed or dropped | Shown | Only its open follow-ups | Found |
| Retired by the person | Hidden; `h` shows it | The same | Found, marked "retired by the person" with the day |
| Flagged by the person | Shown, under Flagged | Shown, with the flag | Found |

- **The person retires** with `a` (acknowledge) a piece, or a wave with all its pieces, and with
  `A` all that is finished, after `y`, which says how many. In the history, `u` takes it back.
- Work that is not finished cannot be retired. The orchestrator has no tool to retire anything.
- The mark tells the orchestrator that the person has seen the work and is done with it. It is no
  approval, and wakes nobody.
- Follow-ups that are open are said first, and stay due. Retiring calls off nothing. `d` on a
  follow-up drops it.
- The line at the top says how much waits to be acknowledged, so that it does not pile up unseen.
- What belongs to a piece is retired with it: results, notes, follow-ups that are done, what
  happened. What belongs to the project alone, such as a note, is retired in the same way.

### Flags

**The person can flag a finished piece, with a line that says why** (`f`), whether it was retired
or not. It is then before both, and a conversation about it is open.

- It reaches the orchestrator as a prompt at its next quiet moment, with the line, the piece, and
  the commit that brought it. The orchestrator answers in the chat and with a line on the flag, so
  that the person can read it in the view, and can answer there in turn.
- **What needs a decision goes to the ledger** as a question of its own, named on the flag. The
  flag holds the talk that leads there, and an answer on it is no approval.
- The person closes the flag. The piece is then as it was before: hidden again if it was retired.
- A flag changes nothing of where the piece stands. It landed, and stays so. Work that comes of it
  is a new piece, which names the old one.

**Where it is in git.** When a piece lands, the program records the commit on the main branch that
brought it: the merge, or the one that the orchestrator named. It is shown in the
history and in every search, so that `git show` leads on from there. Of a dropped piece it records
the last commit of its branch, marked "not in the main branch". Git may lose that one later.

**The size of the record** and of its logs is shown in the history, so that the person sees when
purging is worth building (see Later).

## Several sessions, and one that follows another

- A piece belongs to the session that started it, and that session alone is woken for its agents
  and told of its follow-ups. The person's view shows them all.
- `state` gives a session its own pieces, and one line for those of others.
- A session counts as gone when it ended, or has given no sign of life for ten minutes. Its agents
  are then shown as "not known", never as at work.

### Handing the work to a new session

A session can be lost: it crashed, cannot be resumed, or the person wants a fresh one. **The person
gives its work to another,** in one of two ways:

- `/foreman take` in the new session. It lists the sessions of the project that have open work, by
  name, last sign of life and what is open, and the person picks one by the beginning of its ID,
  which stays the same while sessions come and go.
- `t` in the view, on a session under `p` (sessions): the person picks who gets the work among the
  sessions that are open in the project.

A new session is told that there is work without an orchestrator, and takes none by itself. No
session can take over on its own, nor give its work away.

**All that was the old session's goes over in one step:** open pieces and waves, follow-ups, open
flags, notes and standing approvals. The view shows from whom and when.

**The new session gets a page to begin from,** the state page and, once, what only a newcomer needs:

- what the old one last asked its compaction to keep, with its day;
- each agent that was at work: its piece, what it was told to do, its last sign of life, and where
  its transcript is. They ended with their session and are not started again by themselves;
- each worktree with changes that are not committed, since an agent may have been in the middle;
- jobs still running: the runner is a process of its own, may outlive the session, and its result
  counts as any other. The new session is woken when it ends;
- the open decisions that the old one raised;
- each worktree where a `break` job was the last to run.

**If the old session is still alive or comes back,** it is told at its next prompt that its work went
to another, and which. It no longer orchestrates, its calls that would change those pieces are
refused, and the view warns before the person takes work from a session that is not gone.

**Answers to what the old session asked** go, in the ledger, to the chat that asked, and would wait
there for good when given in the ledger's terminal view. The new session therefore sees every such
answer on its state page, as `foreman` reads it from the ledger, and is woken for one that comes
later. It settles the decision with the ledger's own tool. The ledger needs no change for this.

## Wake-ups

- The notice that an agent waits on its own background work is held back when it is Claude Code's
  fixed text, and recorded as a sign of life. A report in the agent's own words always gets
  through. If a later Claude Code words the notice otherwise, it comes through as before.
- **A final report always gets through,** and so does the word that an agent failed or was stopped.
  When an agent ends while its piece has changes that are not committed, or a job that was cut
  off, the page says "ended, unfinished".
- **Since that notice was also a sign of life, silence is watched.** An agent without a tool call,
  and without a job at work or in line, for 20 minutes, or 45 when it said that it waits, wakes
  the orchestrator, once for each silence.

## The person's view

`foreman view`, in any terminal, opens at the project of its folder:

```
 wovenspec                         2 to acknowledge · since you last looked: 4 h 10 min
 ─────────────────────────────────────────────────────────────────────────────────
 WAITING ON YOU  2
   ? D-HVRT  worktree init: refuse without --durable?        holds worktree init
   ? D-RGQ4  Install the new build?                          holds nothing
 FLAGGED  1
   ⚑ W-04 store hold      you: does this also cover the JVM loader? · answered
 LANDED  2 new
   ✓ Wave 1226-3    PR #627 · full checks passed
       Module hints · 3 commits · review: 2 found, 2 fixed
       Loader refusals · 5 commits · review: 4 found, 4 fixed
 COMMITTED  1
   ● Edge table           fix/edge-table · review running, 6 min
 IN DEVELOPMENT  2
 ▸ ◐ worktree init        Opus, 22 min · 1 open finding · review older by 3 files
   ◐ Windows rename       Opus, 9 min · no review yet
 JOBS  2
   ▶ full checks, wave 1226-4    12 min · 31 of 72 GB · alone
   ⚠ breaking: resolver without its bound    waits
 ─────────────────────────────────────────────────────────────────────────────────
 orchestrator: 358k of 1M · 3 agents
 Enter details  a acknowledge  f flag  h history  k stop a job  s what happened  ? keys
```

- **It never asks the orchestrator anything,** and refreshes by itself.
- Enter opens a piece: commits, agents, results with their logs, reviews, decisions, follow-ups,
  notes.
- **On a question, Enter opens the ledger's own view at that decision,** in the same terminal,
  and leaving it comes back here. So there is one way to answer, and no command that an agent
  could use to answer in the person's name.
- `k` stops a job with all that it started, after `y`. The orchestrator is told that the person
  did.
- `s` lists what happened, the newest first: landed, dropped, limits hit, agents silent or
  failed, compactions, older results that were said to hold, notes.
- What was told, and not seen, is marked `told`.
- "New" counts from the last time the view was left.
- Keys, mouse, side by side or stacked, and the colors by tags in `view.toml` are as in
  `ledger-pane view` and `adversarial-review view`.

**It is drawn with Ratatui, and designed in Claude Design before it is built.** The sketch above says
what it holds, not how it looks. The person chooses from mockups of:

- the main screen with little and with much under way, and with nothing;
- a piece with its results, reviews, decisions and flag;
- answering on a flag, stopping a job, the history, the sessions and handing over;
- each of these in a wide terminal, in a narrow one such as an editor's side panel, and in a low one.

What they choose goes into a design of the view's own, which they approve, and only then is the view
built. The rest of the program does not wait for it.

**It adapts to the room it has.** Side by side where there is width, stacked where there is not, by
itself or as the person sets it. Where rows are few, the parts give way in this order: what landed
first, then what is committed; what waits on the person and what is flagged go last. A part can be
folded. A change of the window's size loses neither the selection nor what is being typed.

`/foreman-terminal` puts the program at `~/.claude/foreman/bin/`, where the runner is called too, and
says how to start the view.

## Links to the other tools

| Tool | What it gains | What it prints |
|---|---|---|
| `ledger-pane` | `ledger-pane read --project <folder>` | Open decisions, and settled ones since a given day or by ID: question, options, the person's own words, how it was settled, how it was answered (in the ledger, in the dialog, by Claude, by nobody), when, topic. Never an answer that is held |
| `ledger-pane` | It records when a question dialog closed by itself | |
| `ledger-pane` | `ledger-pane view --decision <id>` | Nothing: its view opens there |
| `adversarial-review` | `adversarial-review read --project <folder>` | Reviews of all worktrees: worktree, branch, exact tree or none, paths, the review it follows on, its pair, where it stands, conclusion, findings by status, cost, the reviewer's model |

- Each prints JSON with the number of its format, reads only, and says nothing of who reads it.
  `foreman` shows what it can of a format it knows, and otherwise that the other needs an update.
- Their own programs read their files, so that their rules stay in one place.
- Each link is on when its tool is there, and can be turned off. One that is off or missing hides
  its part, and the view says so in one line.
- They are found where `/ledger-terminal` and `/review-terminal` put them. Without that, the view
  says which command to run once.

## Claude's tools

| Tool | Does |
|---|---|
| `state` | The state page, one piece, or the context size |
| `piece` | Starts, changes or drops a piece or a wave; answers on a flag; says that an older result holds, or what it landed as |
| `follow_up` | Adds a follow-up, marks one done, records a standing approval or a note |
| `compact` | Has the session compacted |

Each answers in one line, but for `state`. A refusal says what to give instead. Jobs are run in
the shell, by the runner.

**The orchestrator's agents get `state`, to read, and the runner. The plugin refuses them the rest,**
so that none can say that its own older result still holds, or record an approval. It knows an
agent's call by the ID that Claude Code gives with it.

## Settings

| File | Whose |
|---|---|
| `~/.claude/foreman.toml` | The person's, for all projects |
| `.claude/foreman.toml` in the project | The project's, tracked in git |
| `.claude/foreman.local.toml` in the project | The person's, for the project; not tracked |

The later in this list counts over the earlier, with one exception (D-MFJP): **a tracked file may
only ask for more care,** since it may come with a clone. It can lower a limit, add a step to a kind
or a part to the full checks, and name files of the project itself to read. What else it says is
ignored, with a line in the view; `[after_landing]` too, since that would put a stranger's words
before Claude as things to do. In a linked worktree the main checkout's files count, since git does
not copy an untracked one.

```toml
[machine]
share_gb = 72

[full]
parts = ["fast", "docs", "tests", "agreement"]

[limits.break]
gb = 6
minutes = 10

[handoff]
read = ["process/handoff/rules.md"]

[context]
tell_at_percent = [40, 50]

[links]
ledger = true
reviews = true

[after_landing]            # follow-ups that every landed wave or piece gets
do = ["Close its tickets", "Refresh the wovenspec graph", "Ask whether to install"]
```

## Later, in this order

1. **Rules and the config screen.** Rules that come with the plugin and rules of the person's own,
   each to ask, to tell or to decide; global, or for a project; and a screen that shows the ones
   in force, where each comes from, and which the plugin enforces. Only the person changes them.
2. **Whether landing is refused,** and on what: an open finding, full checks not passed, a step
   without any result. To be put to the person with what the trial showed (D-X599).
3. **Purging,** the only true deletion. The person alone starts it, and sees first what would go and
   how much room it gives. A piece qualifies when all of these hold: the person has retired it; it
   has no open flag; a number of days has passed since; a number of commits has come to the main branch after the one
   that brought it; that commit is still in the main branch; and none of its follow-ups is open.
   Dropped pieces are asked about by themselves, since git may not have their code. **One line stays
   of each:** its name, the commit, the day, and how its reviews and checks ended. Git keeps the code
   and the commit messages, but knows nothing of those.
4. Seeing by itself that a branch landed squashed or rebased (`git patch-id`, `git cherry`).
5. **The orchestrator's side of retiring:** leaving finished work out of its own searches, without
   any effect on the person's view; its own flags to the person; and `/foreman tidy`, with which the
   person asks it to go through what is finished. Worth it if the trial shows that its searches
   fill up, or that it has things to raise which no ticket and no decision holds.
6. A pane beside the chat, where the trial shows that the terminal view is not enough.
7. Fixed forms for hand-ins, which checks a change needs, costs for each piece, and which
   worktrees and build folders can go.

## The trial

One wave in wovenspec, whose orchestrator has been asked twice what it needs. It is worth going on
when:

- the person did not have to ask what has landed or is under way;
- the orchestrator kept no status by hand, and asked for no approval twice (its reasoning may well
  be in a file);
- it went on after each compaction without help;
- no full check met another build, no job passed its limit unnoticed, and nobody went around the
  runner;
- no older result was taken for a current one;
- the state page was no longer at the end of the wave than at its start, but for work still open;
- the wake-ups without news are gone, and no silent agent was missed;
- a fresh session, given the work once in the middle of the wave, went on without the person having
  to explain it.

What it shows of steps that were missing or older is kept for the second point under Later.

## Checking it

- **First of all, by trials of their own,** since the rest depends on them: that no final report is
  lost while empty wake-ups are held back, also when an agent is stopped or ended by Claude Code;
  and that the page arrives after a compaction that comes by itself.
- Tests of the program on the six systems, as for the other two, and of the plugin's hooks.
- The runner with commands that grow, that hang, that leave children behind, and that change the
  files while they run.
- By hand on macOS: a compaction of a session of more than 400,000 tokens, and one that comes by
  itself.
- By hand on Windows 11 before the first public release. The trial is on macOS.
- An independent review of each epic.

## Left to the builder

- The database's tables, the shapes of the JSON, and how IDs look.
- How process groups are followed on each system, and which crates that takes. A new dependency is
  put to the person.
- How often the view refreshes, as long as it is not felt in the work of the computer.
- The epics, each of which leaves something that can be used, in this order: the record with the
  state page; compaction; the runner with its results; its line and limits; held-back wake-ups; the
  person's view; handing over.
