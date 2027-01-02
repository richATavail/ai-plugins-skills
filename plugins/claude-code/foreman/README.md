# foreman

For a Claude Code session that coordinates agents, and for you, whose work it is.

- **You see where everything stands** in a [terminal view](#the-terminal-view): what is in development, committed
  and landed, what waits on you, and which builds and tests run. It asks the session nothing.
- **The session stops remembering, and looks.** One page tells it where each piece of work stands, worked out from
  git, your reviews and your ledger. It gets that page again right after each compaction.
- **The plan keeps itself up to date.** For work of many waves, foreman holds [the plan](#the-plan) and updates it when
  something lands.
- **It knows how full its context is,** and can compact itself at a good moment, with its own words on what to keep.
- **Builds and tests take turns.** A job that grows without end is stopped before it takes your
  computer's memory, with all it started. A long one is [handed over](#running-builds-and-tests), so that no agent
  has to wait for it.
- **What an agent knew is not lost with it.** Its [notes and its report](#what-agents-leave-behind) stay with the piece, and the
  next agent there starts with what it needs of them, also after one that was cut off.
- **When a session is lost,** another one takes over its work with one command.

It brings [ledger-pane](../ledger-pane/README.md), which shows what you were asked and approved, and
[adversarial-review](../adversarial-review/README.md) with the reviews of each piece. All three are in one view, and you can
[turn off](#turning-the-ledger-or-the-reviews-off) either of the two.

> **In development.** It is made on macOS. On Windows 11 its jobs were tried by hand, but not yet its view or a Claude
> session with it. On Linux jobs were tried from another computer, and all else only by its automated tests. Expect changes from version to version, and please
> [report](https://github.com/richATavail/ai-plugins-skills/issues) what goes wrong or gets in your way.
>
> **It stops programs.** A build or test started with `foreman run` is stopped at its limits, with all it started; and what it leaves
> running is stopped when it is over. See [Running builds and tests](#running-builds-and-tests).

## Install

In a terminal, and then `/reload-plugins` in Claude Code:

```bash
claude plugin install foreman --marketplace richATavail/ai-plugins-skills
```

That installs ledger-pane and adversarial-review too, or turns them on where you have them. If you uninstall one of them later,
Claude Code no longer loads foreman; to do without one, [turn it off](#turning-the-ledger-or-the-reviews-off) instead.

Then type `/foreman-terminal` once in Claude Code. It puts the program at `~/.claude/foreman/bin/`, where the view and
your agents start it, and says how to give it a short name.

It needs Claude Code 2.1.348 or later, and git. It reads your decisions and reviews itself. Only where the ledger's file is of
another version than foreman knows does it start the ledger's own program, which is there once you have typed `/ledger-terminal`;
it says so when that is needed.

A new version comes with:

```bash
claude plugin marketplace update richatavail
claude plugin update foreman@richatavail
claude plugin update ledger-pane@richatavail
claude plugin update adversarial-review@richatavail
```

On a computer that had it before December 30, 2026 the marketplace has
[its former name](../README.md#its-former-name): write `plugins-skills` for `richatavail` there.

Then type `/reload-plugins` in every open chat, and open foreman's views anew. Until then a chat may no longer
reach foreman; the view then says that nothing is heard of it though it still runs, and does not take it for gone. The programs in `~/.claude/foreman/bin/` and in
the folders of the other two are replaced by that; `/foreman-terminal` is needed only the first time.

After some updates foreman does not work at all in a chat that was not loaded again, since its program is too old for foreman's record.
What is in the record is not lost. You are told what to do:

- **A chat that coordinates work** says once that it needs `/reload-plugins`, in a line that stays in the chat. Claude is told so too
  when it uses foreman there, and that it is to go on without: only you can type that.
- **`foreman run` and the other commands** say that their program is too old, and `foreman run` that your command was not run. Type
  `/reload-plugins` in any open chat, and give the command again.
- **A view that is open** keeps what it last showed, and asks you to close it and open it anew.

A chat that starts before the update is installed says so too. Where `/reload-plugins` changes nothing, run the four commands above, and
then type it again.

To see what it looks like, take [the tour](../../../docs/tour/README.md). To try the view first, with made-up work and without touching anything of yours, run `foreman/demo.sh` in a checkout of the
repository; it takes Rust. `foreman/demo.sh --colors` shows it in other colors.

## Begin

Tell a session what it is to coordinate, for example:

> Coordinate this work with foreman: start a piece for each part, name its ID in every agent's task, and run builds and
> tests with `~/.claude/foreman/bin/foreman run`.

That is all. A session that starts no piece notices nothing of foreman, and pays nothing for it.

**With its first piece a session begins to coordinate.** From then on its agents are followed, also those already at work, empty
wake-ups are held back, and it gets the state page after each compaction. To have that before the first piece, type `/foreman on`.

| You type | |
|---|---|
| `/foreman-terminal` | Puts the program in place for the terminal, and says how to start the view |
| `/foreman take` | This session takes over the work of another one, lost or not |
| `/foreman on`, `/foreman off` | Has a session count as coordinating before its first piece, or no longer |
| `/foreman ledger off`, `/foreman reviews off` | Turns that tool [off altogether](#turning-the-ledger-or-the-reviews-off); with `on`, on again |
| `/foreman notifications off` | Your phone [does not tell you](../ledger-pane/README.md#being-told-on-your-phone) any more that a decision waits; with `on`, it does again |

## Where a piece stands

Nobody ticks anything off. foreman works it out each time:

| | |
|---|---|
| In development | An agent is at work on it, or it has changes that are not committed |
| Committed | Its commits wait to land |
| Landed | All its commits are in the main branch, by git. After a squash the session says which commit it became, and it is marked `told` |
| Dropped | The session gave it up, and said why |

A row of the plan that the session began or built without naming a branch for it stands on the board as well, marked "by the
plan": foreman can then say no more of it than the session did.

What a piece needs before it lands goes by its kind: quick checks, a review, perhaps a second, blind one, a run on another
system, and the full checks. **Each result belongs to the exact code it was about.** Once files change, it shows as older, with
how many files. foreman shows what is missing; it does not stop anybody from landing. When something lands without a check that it
should have had, or with one that failed, the session is asked once why, and its line stays with the piece.

## The terminal view

`foreman view`, in any terminal, in the project's folder:

![The board: a question that waits, then three boxes with work in development, committed and landed, then the jobs](../../../docs/tour/board.svg)

**[A tour of the views](../../../docs/tour/README.md)** shows each screen with a picture, what it is good for and its keys.

| Mark | |
|---|---|
| `✓` `◑` `▸` | Done, done on older code, under way |
| `✗` `·` `–` | Failed, no result, left out with a reason |

- **The tabs at the top** are foreman, the ledger, the reviews, and [programs of your own](#other-programs-as-tabs): `]` goes to
  the next and `[` to the one before, or click one. What you typed, selected and scrolled is kept in each.
- **The line "Now"** says what the coordinating session is at: the [row of the plan](#the-plan) it works on, and whether it is
  working, waits for something, or stopped. It may wait with its turn still open. It waits for its agents and for commands that run in the background, such as one that
  watches GitHub's tests, each with how long it has been there. Below it stands an agent that handed in while something of its
  still runs. Claude Code tells foreman of these, and at times goes on listing a command that is over: a very high age is a sign
  of that. With several sessions there is a line for each.
- **The keys named at the bottom can be clicked** as well, and so can the answers to a question there.
- **Enter** opens a piece, a log, its reviews in the Reviews tab, or a question in the Ledger tab. On a text that
  its row has no room for, it shows all of it over the whole window, to scroll through: what happened, a note, something to be done,
  an approval, a reason. Esc goes back.
- **Esc goes back a step**, in the other tabs too, and from those back to foreman. `q` there goes to foreman at once.
- **`o` opens a file that is named** where you are, [in your editor](#opening-files). In the Ledger tab a text can have
  [links](../../../ledger-pane/README.md#links-to-files-and-web-pages) to files and web pages, to click and to copy.
- **`a`** acknowledges finished work: it leaves the board and stays in the history (`h`). `A` does so with all of it. Nothing
  is deleted by that; [that is a step of its own](#cleaning-up).
- **`f`** flags finished work with a line of yours. The session gets it when it is free, and answers there and in the chat.
  While you type, a click puts the cursor somewhere else, Option or Ctrl with ← → goes a word, and Ctrl-Z takes back a change:
  [the same keys as in the ledger](../../../ledger-pane/README.md).
- **Drag over text to copy it**, on every tab; `y` copies the texts of what is selected.
  [How copying works](../../../ledger-pane/README.md#copy-text), also over SSH.
- **`n`** puts a question to the agent, about the piece, ticket or row that is selected. It is kept in
  [the ledger](../../../ledger-pane/README.md#ask-the-agent-something-for-later), and goes to the session with
  its next message or once it is idle, not at once; it is answered there. Begin it with `!` if it is urgent.
- **`x`** ends what is selected, after you say yes: a job with all it started, something that is still to be done, or a standing approval.
  Where all the pieces, plan rows and tickets are done that an approval names, or that waited for it, they stand beneath it as done, and on the
  state page too. The approval may be for more, as with "W-01 to W-04", which names only the two ends. foreman cannot tell, so it leaves that to
  you and ends none by itself.
- **Each agent's line says how full its context is,**
  and from 70% on in another color.
- **The ledger's box** has a tab each for all that is open, decisions, beads and other tickets, with how many there are. `>` goes to
  the next, `<` to the one before, and Enter opens the item in the ledger. It takes ledger-pane 3.4.0 or later, and shows the beads that are recorded there,
  not all that `bd` has.
- **It shows the topic of the work at hand**: the one that the coordinating session is in, and what a piece waits for. A line says how
  much is left out, by topic.
- **`T`, or a click on the topic at the top, picks what the board shows**: [all chats, one chat, or another topic](#several-chats-in-one-project).
  Esc on the board goes back to all.
- **What work costs** is shown where [Claude is billed by use](#what-work-costs).
- `p` shows [the plan](#the-plan), `e` the events, with what is still to be done and your standing approvals, `s` the sessions, `P` other projects, `m` [this computer](#what-the-computer-is-busy-with), `$` [cost and use](#what-work-costs), `w` [the worktrees](#the-projects-worktrees), `,` [the settings](#seeing-what-is-set), `?` every key of the screen you are on, to press or to click, and this version of foreman. `?` once more shows the whole help and the versions of all three tools, also whether a newer foreman was installed since you opened the view.
- **The keys at the bottom take a second line** where one is too short; in a window of fewer than 24 rows they stay on one. `? all keys` and `q quit` are always there.

It fits a window of 40 by 8 and up; `v` puts the boxes side by side or one above the other.

### Several chats in one project

Two chats can coordinate work in one project at the same time, for example one in the terminal and one in another editor. The view
belongs to the project, so it shows the work of both. Once there is more than one, each piece, plan and line of "Now" says whose
it is, by the name the chat has in Claude Code, and the line at the bottom gives each its own context and agents.

`T` opens a list to pick from:

- **All chats,** as it is at first.
- **One chat:** its pieces, jobs, agents, workers, plan and decisions, and the tickets of its topic. A line says how much of other
  chats is hidden. Enter on a chat in the sessions (`s`) does the same.
- **A topic of the ledger:** this changes only the ledger's box and how much waits on you. The work of all chats stays in view.

Picking changes only what you see. Nothing is moved, no chat is told, and the events and the history still have everything.
**An answer to a decision goes to the chat that asked it,** whatever you picked. **A question of yours (`n`) goes to the chat you
picked;** with all chats shown it goes [by its topic](../../../ledger-pane/README.md#ask-the-agent-something-for-later).

### The plan

For work of many waves, the session that coordinates it can keep its plan in foreman in place of a table by hand. `p` opens it:

![The plan: two releases, and five rows, of which one is done, two are in progress and two come later](../../../docs/tour/plan.svg)

Enter opens a row: its pieces, its tickets, what it links to, and what happened to it. The page of a piece names its row right under
the title, by its ID and its name, or says that it is not in the plan. Enter on that line opens the row.

**A session keeps one open plan, and a project can have several,** one for each session that coordinates work there. The view shows
that of the work at hand, and with several the one made last. `l` lists all plans of the project, also the closed ones, and Enter opens one. For separate strands
of one session's work, group the rows of its plan.

- **To begin,** tell the session: "Keep the plan of this work in foreman". It can take the rows from a document you have. What was
  finished before is entered with its day and pull request, and its history says that it was entered, not seen.
- **It updates by itself when work reaches the main branch.** A merge into a wave's branch does not count. The session then gets
  one message: what landed, what is done, and what can begin. It comes once its turn is over and in the words of that moment: of a row
  that the session settled before, it is not asked. Its page has one line of the plan, not all of it.
- **The session says when it begins a row and when it is built.** A row that has only to land says "built, not landed", and the plan
  counts it apart: `1 of 5 done, 2 built`. Where the session says nothing, a ticket in progress shows which row it is at.
- **Rows** can have parts, come after others, be kept from running beside others, wait for a decision of yours, or be held with a
  reason. One line says why a row comes now or was put off.
- **A row is done by itself only if** its scope was called complete, no ticket of it is open and nothing holds it up. Otherwise the
  session is asked. **What foreman cannot see, it does not take for done:** while `bd` does not answer, it says so and waits.
- **Beads are optional.** Name a bead or an epic in a row, and foreman counts what is closed as `bd` has it, and says which open
  ones are in no row. With a plan, the ledger's box on the board leaves beads out.
- **Tickets of GitHub, Jira and other trackers count too,** as the ledger has them; this takes ledger-pane 3.6.0. foreman does not ask
  those trackers itself. The row says when the ledger last heard of them. One that was closed when it was last looked at more than a
  day ago does not end a row by itself: the session is asked.
- **A question of yours that became a bead shows its row.** In the ledger's tab it says `plan P-1 B`. Enter opens the question, and
  Enter again goes to the row.
- **If the main branch is moved back,** the session is told which rows that concerns. Once the work is
  there again, it is told that it landed.
- **`r` in the plan renames it,** and the session can too. What was added since you approved the plan is marked `new`, and one line above the
  rows says how much that is: nothing waits for you for it.

#### Releases

You pick in the plan what goes into a release. The list is then settled, you see how far it is, and "Build and release version 1.0" is all
that you have to tell the session.

![A release: two rows are in it, and one that they need is not](../../../docs/tour/release.svg)

- **`t` on a row** asks into which release it goes: one that is there, a new one, or none. The releases stand above the plan, each with how
  many of its rows are built. Enter opens one.
- **"Needed, and not in it"** names what has to be done first and is in another release or in none. foreman puts nothing in by itself.
- **`c` in a release closes its list,** or opens it again. While it is open, the session changes it too. Once it is closed, the session has to
  ask you, in the ledger, before anything goes in or out, also as a part of a row that is in it. Its question has to name the release and
  the rows, and only an answer that begins with "yes" counts, given after the list was closed: foreman does not guess what other words mean.
  Your answer stays with the row. Only you open a closed list again.
- **"Build and release version 1.0" approves the list as it is closed,** that one release and nothing after it. If the list is still open, the
  session shows it to you and asks once.
- **A small fault that is mended on the way** needs no question. The release lists it under "Also mended". New features are always asked about.
- **While it is under way,** the board has a line for it: how much is built, and what the session waits for, such as tests elsewhere. If
  you change the list then, the session is told.
- **How your project makes a release** is up to it: write the steps into a document of the project, and name that in `.claude/foreman.toml`, so
  that a session which never released anything knows them. foreman itself pushes, tags and publishes nothing.

```toml
[release]
how = "docs/releasing.md"
```

A name that a row was already for, such as `1.0`, is a release with an open list. One whose rows were all done without that is not shown any more.

The plan is in foreman's record on this computer. For anyone else, and for safety, it goes into a file:

| Command | Prints |
|---|---|
| `foreman plan` | The plan in the terminal, and which session keeps it. With more than one, name it: `foreman plan P-1` |
| `foreman plan --markdown` | A table for a document of your project, and beneath it the open tickets of each row. The same plan gives the same text |
| `foreman plan --export` | All of it, for a session to make it again from |

Nothing is written into your project by itself: `foreman plan --markdown > docs/plan.md` is yours to run, or the session's.

### What work costs

Where Claude is billed by API use, as in many companies, and not by a subscription, the view and the session's page say what it comes
to: today and this month over all projects, each project's month, the coordinating session with its agents, each agent, and each piece
by the agents that worked on it. The board's line on it also names the last month before this one.

`$` in the view shows where it went:

![The page on cost: how much of the month's budget is spent and where that would end, who spent it, and by model, project, piece, chat and day](../../../docs/tour/spending.svg)

- **Against your budget:** this month and today, and what the month comes to at this pace. `←` and `→` go to other months.
- **Who used it:** the chats themselves, or their agents: reviewers, workers on pieces, and every other type by its name.
- **By model, project, piece, chat and day.** Enter opens a project or a piece.
- **With a subscription there are no dollars.** The page then shows each limit beside how much of its time is gone, and the same tables in
  tokens. A share there goes by what the tokens would cost, since one that is read from the cache counts for far less than one that is
  written. How Anthropic counts them for the limits is not public.

`foreman cost` prints the last twelve months, this month by project, and the last days, where Claude is billed by use.

**All chats on this computer count,** also those from before foreman and those that it does not watch. Claude Code keeps a file of
each chat and of each agent, and foreman reads how many tokens each answer took. This is what to know about it:

- **Claude Code deletes those files after 30 days** unless its setting `cleanupPeriodDays` says otherwise. What foreman read by then stays.
  So open the page, or work with foreman on, once a month at least.
- **Nothing that was said is kept.** foreman keeps the ID, project and start of a chat, the type of an agent, by day and model the
  tokens and dollars, of each answer its time and amount under a number, so that none counts twice, and the paths of the files. An agent's name and task are only looked at for whether it is a reviewer, and Claude's answers not at all.
  All of it stays on this computer, in `~/.claude/foreman/spent.db`.
- **It is an estimate, never the bill.** It goes by Anthropic's public prices. As a chat ends, Claude Code writes down its own total
  with what each model cost: from that foreman learns the prices of a company that has others, and what compactions took. Of a
  chat that is still open, or that ended without a word, they may be missing for a while.
- **What is not in it:** other computers, Claude in the browser or in other programs, and chats whose files were gone before foreman
  read them. The dashboard of your company or your provider has those.
- **The price of a new model** is guessed by the newest one of its kind until a chat with it has ended. The page says so.
- **With a subscription and a billed account on one computer,** only those chats count in dollars that foreman saw being billed.
- **Reviews are in it.** Their reviewers are agents of the chat that started them, so what they cost is part of that chat's amount. What
  stands beside a review is its share, not something to add.
- **Days and months are those of your computer's clock.** Billing pages often count by UTC, so a single day may differ.
- **A budget** for a day or a month is set in `~/.claude/foreman.toml`. Once it is reached, each open session shows you a line, once, and
  the one that coordinates work is told. **Nothing is stopped.**
- The first time, all files are read, which takes seconds for a few gigabytes. The page says how far it is. Later only what is
  new is read. Where Claude is billed by use, the board and the sessions read on by themselves, so that a budget counts everything.

### When a usage limit is reached

With a subscription, everything stops once a limit of 5 hours or of the week is used up. foreman brings the coordinating session over that:

- **Before it:** once 85% of a limit is used, the session is told, once. It is to begin nothing large, have its agents write down what they have, and
  leave its next steps with foreman for when the limit starts anew.
- **After it:** two minutes after the limit has started anew, the session gets a prompt: what it left, which of its agents failed when the limit was
  reached, and to look at the state page first. Then it goes on.
- **Also when it left nothing:** a session that the limit cut off in the middle is woken all the same.

The board says it in the line of the session, `stopped 14:10, wakes Dec 31, 13:02`, and under "To be done", where `x` calls it off.

- **The chat has to be open,** and the computer awake. A closed chat gets it when you open it with `claude --resume`, and a sleeping computer once it wakes.
  If another session took over the work, that one gets what was left.
- **It does not get in the way of Claude Code,** which may go on by itself after a limit: a session that has gone on since is not woken.
- **While another limit is still used up,** foreman waits for that too.
- `wake = false` under `[subscription]` in your own settings turns off that sessions are woken which left nothing, also for one that was cut off before. What a session left for a time
  is given to it all the same.

You can also ask a session for something at a time: "look at the queue again at 6 pm". It leaves that with foreman in the same way.

### What the computer is busy with

`m` shows how much memory and how many cores are in use, and by what: each Claude session of any project with all that it started, foreman's
jobs, and everything else. Enter lists the programs of a line. [The tour has an example](../../../docs/tour/README.md#this-computer).

- **It is for you alone.** No session or agent gets any of it from foreman. It is measured while you look at it, and is not kept.
- `x` stops a job there, as on the board. Sessions and other programs you end where they run.
- What a session started counts for that session, but jobs stand by themselves. What still runs after its session has ended stands under
  everything else.
- The system does not tell what every program of another user uses. The page says of how many.

### The project's worktrees

`w` lists them: which are in use, which hold work that has not landed, and which are free, with the size of each and how much of
that build folders take. `o` opens the folder in your editor, and Enter shows its files that are not committed and each build folder.

![The worktrees: two in use with work that has not landed, two that are free, and the main checkout, each with its size](../../../docs/tour/worktrees.svg)

- **It is counted when you open the page, or an agent asks,** and never by itself. The sizes are kept with when they were counted;
  `r` counts them anew. Leaving the page ends the counting.
- **Free** means that all its commits landed, also by a squash that foreman knows of, that nothing is uncommitted, and that no piece, job
  or Claude session is there. A job for another of your computers counts as there until its code was sent. Where foreman cannot tell, it
  says so.
- **`d` on a free one deletes its build folders.** The worktree stays, and the next build makes them anew.
- **`D` on a free one removes the worktree,** and its branch stays. git does so without force, so it refuses where something is not
  committed.
- Both first ask, with what would go and how large it is. What git ignores and so has no copy of, such as a `.env`, is named there, and
  the programs that are at work in the folder.
- After your `y` the worktree is looked at once more. If somebody began to work there, or something else changed, nothing is deleted.
- Only you can do that, and only in the view: no agent has a tool for it. What was deleted stands in what happened (`e`).
- A build folder is one that git ignores and that a build tool made: those of Cargo, Gradle and Swift, `node_modules` and Python's
  environments. `build_folders` under `[worktrees]` names more. Only your own files may do that, and the question says which folders
  are build folders by that alone, since anything could be in them.
- A repository of its own in such a folder keeps it from being deleted while it has commits or files that are nowhere else.
- Agents are never sent any of it. They can ask with foreman's tool `state`, for this project only.
- Clones of the project that are not its worktrees are not in the list, since git does not connect them.

### Other programs as tabs

A terminal program of yours can have a tab too. In `~/.claude/foreman.toml`:

```toml
[[screens]]
name = "Git"
command = ["lazygit"]
```

Going to the tab gives the program the whole window, in the project's folder, until it ends; then foreman is back. It starts anew
each time. The command is run as it is written, without a shell. It counts only in your own file: one that a project names is
ignored, with a note, and a program that lies in the project is not started.

### Turning the ledger or the reviews off

| | What it does |
|---|---|
| `/ledger off` or `/foreman ledger off` | The ledger has no tools and no pane, records nothing, and Claude is told nothing of it |
| `/review-pane off` or `/foreman reviews off` | The reviews have no tools and no pane, and no reviewer is followed. Their two skills stay in Claude Code's list and say that they are off |
| `ledger = false` or `reviews = false` under `[links]` | Only foreman leaves it out. The plugin works on |

The first two are for all your projects. They hold in new sessions, and in an open one after `/reload-plugins`; the same with `on`
undoes them. What is off has no tab in foreman, and with the reviews off no piece is said to lack one. Nothing recorded is deleted,
but what happens meanwhile is not recorded. `ledger-pane view` and `adversarial-review view` still start by hand.

### Opening files

`o` opens the file that the selected row names, or the page of a piece, a row of the plan or a bead. In a log it opens the place of an
error. A click on a file's name there does the same. The ledger's terminal view has it too, from version 3.6.0 on.

- **A word is a file only if it is there**: in the project, or in a worktree of it. For a piece its own worktree comes first. A short
  name such as `plan.md` counts where a file of git's ends so. If several do, you are asked which, among
  the first nine. Nothing outside the project is opened.
- `src/pay.rs:42` opens at that line, in editors known to take one: Zed, VS Code and its like, the JetBrains IDEs and
  Android Studio.
- **It opens within its project**, in those same editors, and the project opens first if it is not open yet. An agent's
  worktree is a project of its own, so you see the agent's code and not your checkout's. Zed and VS Code get the whole
  checkout or worktree. JetBrains' IDEs and Android Studio get the folder in it whose build the file belongs to, such as
  `android/`, or the nearest one that you opened in such an IDE before. They ask once per folder whether you trust it, so
  also for each new worktree.
- **An open project may run something**, such as a task that starts with its folder or a language server that it names.
  Some editors ask before that and some do not, as when you open the folder yourself. An editor that only the project's own
  settings chose gets the file alone.
- What an editor leaves in the folder is not counted as an agent's change: `.idea` but for its `runConfigurations`; `.gradle`,
  `.kotlin` and `local.properties` beside a Gradle build; Cargo's `target`; and a `Cargo.lock` or Gradle wrapper that git does not know beside a build that it
  does.
- **Which editor:** the one that you set, else the one in the project's `foreman.toml`, else the one you set for adversarial-review,
  else Zed, IntelliJ IDEA or VS Code, whichever is there. You can set one for each kind of file, for all projects or for one:

```toml
[open]
editor = "zed"                  # a name on your PATH, or a whole path

[open.with]                     # the first pattern that fits counts
"*.md" = "~/bin/my-markdown"
"*.rs" = "zed"
"*.kt" = "studio"               # Android Studio; "idea" is IntelliJ IDEA
"*.java" = "idea"
"docs/**" = "code"
```

`zed`, `idea`, `studio` and `code` are found where they are installed too, without being on your PATH.

Enter on a bead in a row of the plan shows its whole text, and `o` there opens the files that it names.

### Colors

`,` and then `c` shows every part of the screen in the colors it has now. Tab goes from foreman to the ledger, to the reviews, and to
all three at once, which then get the same for the parts that each of them has.

![Every part of the screen in its colors, and beneath them the colors to pick from](../../../docs/tour/colors.svg)

Enter on a part changes it: `↑` and `↓` go from the text's color to the background and to bold, dim, italic, underline and reverse, and
`←` and `→` pick. `#` begins a color of your own, such as `#16181d`, and `r` puts the part back as it comes. What you pick is seen at once,
of foreman on its whole screen, of the other two on this page. Nothing is written before you saw the lines and said `y`, and all else in the
file stays, also your comments.

To write them yourself, use `~/.claude/foreman/view.toml`, with the same words as for the ledger and the reviews. A change shows at once.
`foreman view --looks` prints all there is, to start a file from:

```toml
background = "transparent"      # or "opaque", or any color: "blue", "#16181d"
layout = "auto"                 # or "side", "stacked"

[colors]
landed   = "bright-green"
selected = { text = "black", background = "magenta", bold = true }
border   = { text = "#44475a" }
```

## Running builds and tests

```bash
foreman run --piece W-12 --as quick -- cargo nextest run -p core
foreman run --wave 12 --as full --alone -- ./gates.sh
foreman run --piece W-12 --as break --why "the lock left out" -- cargo test lock
```

- **All projects share one line,** but a session hears of other projects only how many jobs they have. You see all of them in the view. A job waits until there is memory for it. It says how much with `--gb`; without that, foreman takes
  what the same command used the last time, or 8 GB. `--alone` waits for the computer to itself.
- **A short job may go ahead of one that waits**, if it should be over before that one could start: by its `--minutes`, or by how long the
  same command took the last time. If nobody knows when the running jobs end, only one of 10 minutes or less goes ahead. So
  give a build that you know to be short its `--minutes`.
- **Cores are shared too.** A job says with `--cores` how many it takes, and waits until they are free. Without that, foreman takes what
  the same command used on average the last time (on Windows, programs that live for a fraction of a second are mostly missed in that); the
  first time it holds nothing back for cores. It does not stop a job from using more than it said, so give your build tool the same number,
  such as `cargo build -j 4`.
- **All jobs together may hold three quarters of your memory.** Beyond that, the one furthest over what it expected is stopped. The message
  names what held the most of that job's own memory.
- **A job also waits while something else fills the computer,** such as a build that was started without foreman: until the memory it needs is
  really free, with a twelfth of all to spare, and the cores that others leave are enough. While macOS warns that memory is short, or calls
  it critical, a sixth is to spare. Where nothing tells what a job needs, foreman guesses 8 GB, and waits only
  until a sixth of what all jobs together may hold is free, if that is less. No job waits for more than three quarters of the cores.
  The session hears whether it waits for memory or cores, how much of them has to be free for its job, and where that may be only
  foreman's guess. How much other programs hold, and which they are, it is never told.
  After 10 minutes the job begins anyway, so that a program that always runs cannot hold it up for good; `wait_minutes` under `[machine]`
  sets another time, and 0 has it not wait.
  On a Mac no job begins while memory is [so short that it would be stopped for it](#what-it-cannot-do), whatever `wait_minutes` says. It
  then waits "for memory to come free", and that time does not count toward the 10 minutes. `m` in the view shows you what is in the way.
- **`break` is for tests that break something on purpose.** They are stopped at 6 GB and 10 minutes, and need `--why`, which
  you see while they run. With any other job a `--why` is only kept with it. Until all is checked again, the folder is said to perhaps still hold the fault. Where a test breaks things only
  in a copy, the session can say so with `--in-copy`, and the view shows that it was said.
  The 6 GB hold for all that the command starts, so also for a build before the test. When a job is stopped at this limit, the message
  names the programs that held the most. Where those were mostly compilers and linkers, it says that it was the build and no test, as it
  seems, and what may help: fewer build jobs, such as `cargo test -j 2`, or an ordinary build before it, run with `--as build`.
  A script that finds out itself whether the fault was caught prints `foreman-break: caught`, or `missed`, in a line of its own, and
  the result says that, whatever the exit code.
- Any other job has 3 hours, or `--minutes`, which counts what the command builds first, and not the time in line.
- **`foreman stop 197`** has a session take back a job that it or one of its workers ordered, or that is of its own work, in line or
  running; `foreman stop 81 82 83` takes back several. It is told when a full run still waits though its branch has newer commits, and
  when it orders a command that already waits for the same work, in the same worktree, in a job that it could stop.
- **You stop any job with `x` in the view.** Each has its number there, so that you and Claude can name the same one: "stop job 81". The
  box shows five at once, those that run first; go down in it for the others.
- **foreman says early which quick checks the code lacks:** before full checks and those on another system, as a review of the piece
  begins, and once the piece was merged into its wave, which the session hears at the end of its turn. It refuses nothing. If your project has several quick checks,
  name them under `[quick] parts`, and run each with `--part`: a quick check without a name, such as the tests of one repair, then does for
  none of them.
- **A job runs on the code of the folder it is started in.** For a piece or wave whose code is not there, foreman refuses a build or a
  check before it takes its time, and names the folder to start it in. That a script goes there by itself is not enough. `--anyway` runs
  it all the same; the state page then says where the result is from. `measure` and `break` run anywhere, as do reviewers' copies,
  clones, and jobs on another computer.
- At a limit, everything the job started is stopped. When a job is over, what it left running is stopped too, except
  build servers you name.
- It says first which job it is, `job 197, quick checks, W-12`, and at the end what came of it, with the end of the log where it
  failed. Put no pipe after it, such as `| tail`: the exit code would be lost. The logs are in `~/.claude/foreman/logs/`.

`foreman --help` has the other options, such as many commands from a file, or a job on [another computer](#jobs-on-another-computer).

**Do not allow `foreman run` with a `*` before the command in Claude Code's permissions.** The `*` could hold a `--` and any
command of its own. A rule is as narrow as it looks only when all before the command is written out, such as
`Bash(~/.claude/foreman/bin/foreman run --piece W-12 --as quick -- cargo nextest run *)`, and then it is for that piece alone.

**Hand long jobs over.** An agent that waits for more than five minutes has all it knows loaded again when it goes on. So it writes down
what the job is for, what counts as passed and what comes next, and ends:

```sh
foreman run --piece W-12 --as full --then notes.md -- ./gates.sh        # who coordinates is told, with the notes
foreman run --piece W-12 --as full --if-failed notes.md -- ./gates.sh   # one line if it passed, the notes if not
```

**A job that takes longer than expected is no trap.** Every job runs on its own from the start, and `foreman run` only watches it. To an
agent it comes back after 4 minutes, with exit code 75 and the words that this is no result. The job goes on, and the agent chooses:

```sh
foreman hand 197 --then notes.md   # hand it over as it runs, and end
foreman wait 197                   # watch on, for the result or another 4 minutes; what a reviewer does
```

If an agent ends without either, the job goes on, and the coordinating session is told of its result and that there are no notes, but for the cases below. A job that
the session started itself, with no agent of it at work then, is told as its own, in one line:
`Your job 41 of W-12 is over: quick checks, passed, 4 min · log …`. An agent of a chat has the same ID as the chat. So where one was at work,
foreman says that the session or an agent of it started the job, unless the agent's conversation shows that it did. Where a
[worker](#workers-in-the-background) ran it, the message names that worker and says where its report is, if it left one since; of a worker that foreman only
watches it gives the last words and the log. Where another chat ordered the job, it says
"another session", whoever was on the piece. A worker is named only where it is certain that it ran the job:
one that foreman watches, only if you gave its session with `--session`.

Of a job without notes the session is told nothing where whoever ran it was at work as it ended and has reported since, also not if it
failed: that report is where to read of it. foreman goes by this only where it is certain. Of an agent, its conversation has to show that it ran the
job itself and let go of it. The agent must have completed with a report, or the worker be done with words of its own. In every other case the session is
told once that one is over: where it failed, was stopped or was cut off, as by a usage limit or when its session was closed, where foreman only watches it, and where it had
ended before the job did. A job that the session itself stopped, or the worker that ran it, is not told of either; one that another chat stopped is,
and so is one that ended by itself before the stop reached it. Once the piece has landed, a job that passed is not told of any more. One that
failed is, by the same rules, also where it failed before the landing.
Nothing is said while a step of the piece
[runs by itself](#pieces-that-go-by-themselves). While another worker is at work on the piece, that one
has five minutes to ask for the result first. The session is told nothing at all where an agent or a worker of that work has asked for the result. If you looked at it with `foreman wait` yourself, the session is told all the
same. foreman cannot see who reads a log, so an agent gets the result with `foreman wait` and not from the log. Both commands take only jobs of the project whose folder they run in. For a
command that itself ends with 75, `foreman run` gives 1. If the
agent is stopped while `foreman run` still watches, the job is stopped with it. Your own terminal waits to the end. Put `foreman run` around a
script and not into it: the script would take the 75 for a failure. `watch_seconds` under `[agents]` sets another time, and 0 has agents
wait to the end.

foreman does a job that was handed over by itself, in the same line and with the same limits, also when Claude Code is closed. You can stop it in the view.
The coordinating session gets one message once all that was handed over for a piece is done. What it or the worker that ran it stopped is left out,
unless an agent of it at work on the piece, or on none that is known, may have done so; `foreman notes W-12 --agents` has its notes. Each job
stands in the message with its number, how it ended and its code, and says so where the result counts for no code, as when files changed while
it ran. Files may also change while it waits for its turn. It says so where it began on another commit than it was handed over with, or with files
changed though all had been committed, or the other way round. Where files were changed already as it was handed over, it cannot tell whether they
changed again. Notes that come again, also with lines added at their end, are shown once, with the number of the job that has them. The message comes
again until the session has it. An agent in the middle of writing should rather wait: a fresh one would have to read everything again.

**Without `--piece` and `--wave`** a job is for the open piece whose worktree it is started in: the folder that has the piece's branch checked
out, or else the one that was given for the piece, unless that has another branch by now. The state page names the same folder. Anywhere else,
such as in the main checkout, in a clone or in a second folder with the same commit, it is for no piece, and one line says so. It runs and has
its result like any other, but it counts for no step and cannot be handed over, since nobody coordinates it.

**Reviewers** build in a copy and don't know the piece. Without `--piece` and `--wave`, a job there is for what the
review is of, as adversarial-review has it, or else for no piece. A step of your own is one of pieces, so in the copy of a wave it is for none. Among the piece's jobs it is
named `review's build`. The reviewer has to be in the copy when it starts foreman; a script that goes there by itself is not enough. So one
line does for all in the `[[building]]` settings of adversarial-review:

```toml
how = "Run every build and test like this, and change into your copy first, not in a script: cd <your copy> && ~/.claude/foreman/bin/foreman run --as build -- <command>"
```

### Jobs on another computer

A job can run on another computer of yours, such as a Windows PC for the tests of that system, and stands on the board like any other: with
its time, its memory, its output, and `x` to stop it.

Set it up once, in a terminal of your own. `ssh winbox` has to work from there without asking anything:

```bash
foreman computer add windows winbox
```

It says what it would put there, and where, and does it after your `y`: foreman's program, in one folder, `.claude/foreman/there` in your
home folder there. `--folder` names another. That computer also needs git. Which login shell you have there does not matter: foreman is tried
with sh, bash, zsh, tcsh, fish and nushell, and on Windows with PowerShell. Then a session runs a job there like this:

```bash
foreman run --on windows --piece W-09 --as system -- cargo test
```

You can add as many computers as you like, each under a name that you choose: `foreman computer add linux my-linux-pc`, and a session says
`--on linux`. The settings screen, `,` in the view, has the command too, and `C` copies it. Each has its own part in `~/.claude/foreman.toml`, with settings of its own, and its own line of jobs, so jobs on two of them run at the same time.

- **The files of the folder here are sent by themselves,** also those that are not committed, and the result counts for exactly them. What
  git does not know is not sent, and foreman says which files those are. There is one folder there for each project, which all
  its worktrees share. It is kept, so what a build left out of git stays, and the next one is quicker. Only the files are sent, not the history. What git keeps elsewhere is not: files of Git LFS come as
  their pointers, and submodules stay empty.
- **Git is used there only in foreman's own folder,** `code` beside its program. There it makes an empty repository for each project, takes in
  the files that are sent, puts them in place and removes those that no longer belong there. It makes no commit there, knows no remote and
  pushes nothing. foreman has git do nothing in a repository of yours there, and changes none of your git settings. Your git here makes one commit without a
  past of the files that are sent, on no branch.
- **A job needs room on the disk there:** where less than 10 GB are free, nothing is sent, and foreman says so. It deletes nothing by itself. `free_disk_gb` under the computer
  in `~/.claude/foreman.toml` sets another number, 0 for no matter how much. The first build needs as much as a whole one does here.
- **A folder for each worktree:** in one folder, two pieces on very different branches undo each other's build. With `worktree_folders = true`
  under the computer in `~/.claude/foreman.toml`, each worktree has its own. The first build in each starts from nothing and takes as much of the disk again. Jobs
  still go there one at a time.
- **Nothing is deleted there by itself,** also not when a worktree here is removed. `foreman computer clean windows` lists the folders there with
  their sizes and what each is a copy of, and which of those are gone here. With the names of some it deletes them, after your `y`.
- **A try for no piece:** `foreman run --try --on windows -- cargo --version` shows how that computer does. It sends the files like any job, and counts for
  nothing.
- **Giving way:** with `low_priority = true` under the computer, jobs there leave the processor to whatever else runs.
- **In a container,** or whatever else you want around each job: see [below](#jobs-in-a-container-there).
- **What you set there counts, or no job goes:** where foreman does not understand something under the computer, such as a mistyped name, or the foreman there
  is too old to know it, nothing is sent, and it says what is wrong.
- **The command runs in the same folder of the project** as the one you order it in.
- **The job goes on when the connection is cut,** or when your Mac sleeps or restarts. The view says since when there is no answer, and foreman asks again until
  there is one. A stop that you ask for meanwhile is carried out then.
- **The limits of time and memory are kept there,** and a job there waits for its turn there. One job at a time is sent to a computer.
- **Two lines of jobs on one computer:** add it twice, under two names and with two folders, such as
  `foreman computer add small my-linux-pc --folder foreman-small`. A long job and small ones then run beside each other. Say with `--gb` and `--cores` what
  each takes: a job waits there while the memory or the cores that it needs are in use, by the other line too, though not for longer than `wait_minutes`. Neither
  number is a wall; only a [container](#jobs-in-a-container-there) is. On a Mac there a job also waits for memory to come free, as it does here, whatever
  `wait_minutes` says. Each line has its own copies of the code and its own builds, so both take room on the disk.
- **`--bring target/report`** fetches a file or a folder that the job left there. It goes beside the job's log, never into your project.
- `foreman computer` lists your computers and whether each answers. `m` in the view shows them too. `foreman computer remove windows` takes
  foreman away from there again, with all that it made. Other files in its folder stay, and it names them. After an update of the plugin, foreman brings the program there up to
  date before the next job.

#### Jobs in a container there

foreman runs a job there as you, with your files and the network. Where you want a wall around it, name what each command is run with, in your own
`~/.claude/foreman.toml`:

```toml
[computers.linux]               # beside its ssh and program
run_in = ["docker", "run", "--rm", "--init", "--name", "{id}", "--network", "none", "--memory", "{gb}g", "--cpus", "{cores}",
          "--user", "1000:1000", "--volume", "{folder}:{folder}", "--workdir", "{here}", "my-build-image"]
stop_with = ["docker", "rm", "--force", "{id}"]
```

- **What foreman puts in:** `{id}` is a name that no other command has, `{folder}` the folder with its code, `{here}` the one it runs in,
  `{gb}` and `{cores}` what was said with `--gb` and `--cores`. Without those it is 8 GB, or what a `break` may take, and all cores.
- **`stop_with` is needed for a container,** since that is no child of the command that starts it: foreman runs it after each command, however that ended, so
  that nothing goes on once a job is stopped or over its time.
- **The limit of memory is the container's to keep.** foreman sees only the command that starts it, so what it says of memory and cores is that command's.
- **So is giving way:** `low_priority` does not reach into a container. Give its command a small share instead, such as Docker's `"--cpu-shares", "128"`.
- **Files have to stay yours:** give your own user and group, or a job's files belong to root, and the next code cannot be put in place.
- **It keeps accidents in, not an agent that means to get out:** one that may use SSH here can run anything there without foreman.
- The commands of `--each` are run by the `sh` in the container.

It is tried with these very lines, Docker 29 and Ubuntu 26.04: jobs that end, are stopped, pass their time, or whose runner is killed, also while the
container is still being made. Nothing was left of any.

**What it is safe from, and what not.** It uses only the SSH that you have: it opens no port, keeps no key, and connects only to a computer
that SSH knows already. Only your own `~/.claude/foreman.toml` can name one; a project cannot, and an agent cannot add one, since that asks
for a `y` in a terminal. What comes back is taken for text and never run. But **an agent that may run commands here can run them there,
as you.** With SSH set up it could before. If you want the key to open nothing but foreman, put this before it in `authorized_keys`
there, with the path of the program:

```
restrict,command="/home/you/.claude/foreman/there/foreman there only" ssh-ed25519 AAAA…
```

Jobs still run any command, and foreman can no longer update itself there: remove it and add it again with a key that may.

It is tried from a Mac with Windows 11 and with Ubuntu 26.04. macOS as the other computer has only been tried in tests on one and the same machine.

### Workers in the background

An agent of a chat ends with that chat. A worker in the background belongs to the project: it goes on while the chat that started it is
compacted, restarted or gone, and whoever takes over the work hears of it. Nobody has to report it, since foreman starts it itself: it
knows the piece, and asks Claude Code how the worker does.

**It is off until you switch it on,** in your own `~/.claude/foreman.toml` or in foreman's settings. A file of the project cannot do that:

```toml
[background]
on = true
```

- **The session starts one** with foreman's tool `worker`: on a piece with a worktree, one worker at a time. It gets its task, how
  foreman's workers work, and what earlier agents left on the piece. It can be one of foreman's sizes, or an agent type of the project.
- **It may do what your own chats may do.** It has your permission mode and rules, and foreman gives it no more. Where it has to ask, it
  waits, the board says "waits for you", and the session is told that this is yours to answer. Claude Code also takes one for waiting
  whose report ends with a question, and may call one working whose report says that something is still to come. For a worker that does a step
  of a workflow, [its last line decides](#pieces-that-go-by-themselves).
- **Enter on it opens it** in your terminal, as `claude attach` does: see what it does, or answer it. **`x` stops it.** What it said stays.
- **When it is done,** the session gets its report, which is also kept on the piece. Told something more, it goes on in the same
  conversation. A worker in the middle of its work gets that once it is done. What it reported before that stays on the piece too, and the
  message on its end says where to read it: `foreman notes W-12 --agents`.
- **After a restart of the computer** it counts as stopped, and goes on when the session tells it to.
- **Its questions in the ledger** stand in the topic of the chat that started it.
- **None is started** once 90% of a usage limit is used, or as much as `until_percent` says.

Claude Code starts one only in a project that you trust; the worktrees of such a project count too. foreman looks for `claude` on the
search path of the chat and where it is usually installed. If it is elsewhere, name it with `program` under `[background]`. All this is
tried with Claude Code 2.1.358 on macOS. A worker that a usage limit cut off has not been tried yet.

### Pieces that go by themselves

A piece mostly goes through the same steps: it is built, checked, reviewed, mended and checked again. In a workflow foreman starts each
step itself. The session says once what the piece is to do, and nobody has to report anything after that: what foreman starts, it knows,
with its beginning, its end and its result.

**It is off until you write a workflow,** for each kind of piece, in your own `~/.claude/foreman.toml` or in the project's
`.claude/foreman.local.toml` that is not in git. A file that git tracks cannot do that. Steps that an agent does are workers in the
background, which have to be on:

```toml
[background]
on = true

[workflows.code]
steps = ["build", "quick", "review", "full"]

[steps.build]
run = "worker-250k"             # a type of agent: one of foreman's sizes, yours, or the project's

[steps.quick]
command = "cargo test --lib"    # a job in foreman's line
if_failed = "build"             # the step that mends what this one finds

[steps.review]
run = "my-reviewer"
if_failed = "build"

[steps.full]
command = "cargo test"
if_failed = "build"
```

- **A step begins once the one before it passed.** If it fails, the step in `if_failed` gets what it found, and then it is done again. If
  it fails a second time, or no step is named, the piece stops, and the session gets what was found. Findings of a review count as a
  failure only in this, that they are mended first.
- **A step gets what was found as far as there is room.** Of a long report it gets the end, and is told where to read what is kept of it. Findings of
  steps that the piece no longer has make room first, the oldest before the others: each such step is then named, with its log, or with
  foreman's tool `state`, which leads to its report. Where the log of a command is gone, the step is
  told to run the command again. What the session itself wrote is never cut. The first task of a piece may have 12,000 bytes, and each later one
  4,000, or more where the first is short. What is longer is refused.
- **Ready means that the code as it is passed every step.** Where the code is another than the one that a check or a review saw, that is
  done again, in the order of the steps, whoever changed it: a step that mends, a reviewer, or you by hand. A review can so be done twice.
  Steps that make the code are not done again: those that an `if_failed` names, and the first step where an agent does it, unless
  it has an `if_failed` itself or is a review. Every other step counts as one that judges, so name the step that builds in an `if_failed`
  where it is not the first. Where a step changes the code each time, the piece stops and says so. A file that git does not know yet is not
  seen by this; you are told of such at the end.
- **Results are read.** A command passes with exit code 0. A step named `review` goes by what adversarial-review recorded: it passes with no
  finding open, where the reviewer found the change ready and looked at all of it, whatever the last word of its agent is. Of a pair of reviews both count. A review that was made and
  left findings has not failed: where no `if_failed` is named, or findings are left after the mend, the piece stops with
  `3 findings to judge` and what the reviewer concluded, and the step has a `!`. They are the session's to judge. It has them mended, or
  settles them in adversarial-review as fixed, deferred or invalid. Once all are settled and the code is still the same, the piece goes on
  as if the review had passed; where the code is another, it is reviewed again. If
  adversarial-review has no review of the branch, or cannot be read, the step does not pass; call a step that another reviewer does something
  else than `review`. Every other agent has to end with `passed` or `failed` on a line of its own, which foreman tells it. Where that is missing
  nobody knows how it went: that never counts as passed, and the session gets it.
- **That last line also ends a step whose report asks something,** such as what is to be decided, or says that something is still to
  come: it has passed or failed like any other, and you need not answer the worker. One that waits for a permission, whose last words are a
  question without that line, or that waits with something of it still running, waits for you.
- **Where a command of the worker still runs after that line,** the step goes on until that has ended: it may be a build that still
  works. Only what Claude Code still counts as the worker's own holds the step, and not a job of foreman that the worker handed over or was let go
  from. foreman cannot tell that from a command that waits for input for ever, so it ends neither the step nor the command. A minute after the
  worker's words the session is told once: whether it ended with `passed` or `failed`, what still runs and for how long, where Claude Code says so,
  and what it can do. If the worker ends its turn again and a command of it still runs, the session is told again. Of a worker that Claude
  Code calls blocked it hears only that the worker waits for you.
- **A worker that stopped without that line,** and that Claude Code still calls working, counts as over after five minutes with nothing of it
  running. They count from its last words, or from the end of the last thing it had running, whichever is later.
- **foreman merges nothing.** After the last step the session is told that the piece is ready. If the piece lands before that, its steps end
  there. A worker still at one is not stopped.
- **The session hears once how each worker of a step ended.** Mostly the one message at the end of the steps says it. Where that no longer
  comes, since the piece landed, was dropped or its steps were stopped by the session, it is told of each worker that ended without
  `passed`, also of one whose finding was being mended or had been; of a review also what it left open. Where the session has the piece go
  on past a step that did not pass, the answer to that says what was found there, unless the session has heard it. If you have it go on in
  the view, the session hears that at its next look.
- **It hears of a command that failed in the same way,** such as the quick checks: once, with the end of what it printed. Mostly the steps
  say it. Where they no longer do, since the piece landed, was dropped, was stopped or went on past it, the session is told by itself; also
  where the command still ran as the piece landed, and failed after that. Where the step was done again, only the last time counts: while
  that runs nothing is said of the earlier failure, nor once it passed, and if it fails too the session hears of that one alone. Of a
  command that the session stopped nothing is said, and the time before it then counts. One that you stop in the view is told of once, as stopped by you.
- **A stopped piece goes on by the steps that its kind has now.** So the session can give it another kind, or you can change the workflow:
  what was done of the steps that stay counts. A piece that goes keeps the steps it began with until it is stopped.
- **The session can have a stopped piece go on with any step,** also with one that only an `if_failed` names. That one gets what the step
  found at which the piece stopped, also where the piece has another kind now that lacks this step. That the step was stopped is no finding. Then the piece is judged again. So you can leave out the `if_failed` of a review where the session is
  to see its findings first, and still have them mended by the step that is made for it. A new piece can begin with any of its steps too, and those before it are left out.
- **Each time it goes on it can be given a new task,** as often as needed. A worker gets the first task of the piece and the last one given. How
  many lie between is said to it, and where it can read them: they all stay on the piece. To read them yourself, ask the session for all
  tasks of the piece, which foreman's tool `state` gives it with `only: tasks`.
- **On the board** the piece has a line such as `by itself · step 3 of 4`. Opened, it shows every step. `x` on that line stops it with
  what runs; Enter has it go on.
- **It waits** while a usage limit is nearly used up or a budget is reached, and while a worker needs an answer from you. Then it goes on
  from the same step.
- **Something has to look** to start the next step: a chat that coordinates, or foreman's view. A step that runs needs neither.

A command named `quick`, `full` or `system` counts as those checks. One with another name says so with `counts_as`, such as
`counts_as = "full docs"` for a part of the full checks. It is tried with Claude Code 2.1.358 on macOS, with a check that failed and was mended.
A step that a usage limit cut off is only tried in tests so far.

### Workers outside a chat

Claude Code tells foreman of the agents that a chat starts. It tells nothing of a `claude -p` that a session leaves running by
itself, or of a program that is no Claude at all: foreman would say "no agents at work" while they are busy. Name such a worker,
and foreman watches it:

```sh
foreman worker add --pid 4711 --piece W-12 --name "Build the view" \
  --session <Claude's ID of it> --log build.log --done build.done
foreman worker                                # who is watched, and how they do
foreman worker says 3 "waiting for the review"
foreman worker move 3 W-12                    # put it onto a piece, while it runs
foreman worker forget 3                       # watch it no longer
```

- **Name its piece,** or have the chat call a tool of foreman first: without either foreman does not know whom to tell, and says so.
- **One on no piece is not on the board,** which has pieces alone: it stands under "Now" as "on no piece". The session is told so, and
  `worker move` puts it onto a piece while it runs.
- **You see it** on the board and with its piece, and the session on its state page: whether it works or waits, for how long, its
  last sign of life and the latest known of it. A sign is a change of its transcript, its log, or a file of the piece's worktree
  that is not committed. The latest is what `worker says` or `foreman note` last said, else what it said itself, else the last
  line of its log.
- **The session is told** when it ends, when it is gone, and when it was silent for as long as an agent may be
  (`silent_minutes`, and `waiting_minutes` for one that waits).
- **Whether it finished** only the file of `--done` says, which the worker writes at its very end: as in
  `claude -p … && touch build.done`. Gone without it, it counts as not finished. A program tells its exit code to nobody but
  who started it.
- **It is only watched.** foreman does not have it wait in line, limit or stop it. What is to have a limit is a job: `foreman run`.
- It stays known over a compaction and a reload, and goes along when another session takes the work over.

### What it cannot do

- A job goes on when its `foreman run` is paused, as with Ctrl-Z, and ends when that is closed.
- What is started without `foreman run` is neither in line nor limited. Jobs only [wait for it](#running-builds-and-tests) for a while,
  and on a Mac for as long as memory is so short that they would be stopped.
- It looks several times a second, and once a second at a job that has done nothing for half a minute, so a job can pass its limit
  for a moment before it is stopped. When less than a twelfth of
  all memory is left, foreman stops a job whatever its limit. On a Mac it goes by macOS's own word as well: there it stops one when less
  than a sixth is free and macOS warns that memory is short, once both have lasted for ten seconds, or at once when macOS calls it
  critical. With a sixth or more free it stops none for that, whatever macOS says.
  It ends one job and then gives the computer ten seconds to recover before another one goes. A `break` job goes first, and else the one
  furthest over what it expected. One that holds less than 256 MB is left alone. Only while foreman's record cannot be used, as when another
  program locks it or the disk is full, do the jobs not know of each other: then a `break` job is stopped, and each other one that is
  over what it expected.
- A program that makes itself a service of the system gets away.
- `--on` with a name that is not one of [your other computers](#jobs-on-another-computer) runs the command here, says so, and counts its
  result as of there: for a script that goes there by itself. The command waits for memory and cores here, and is held to the limits,
  like any job, and jobs of one such name run one at a time. What runs there is not measured then.

## Settings

You need none to begin. There are three files; `foreman settings` prints what is in force and what was not understood,
and `,` in the view [shows it with where each value comes from](#seeing-what-is-set).

| File | For |
|---|---|
| `~/.claude/foreman.toml` | You, in every project |
| `.claude/foreman.toml` | Everybody in this project, in git. **It can only ask for more care**, since it may come with a clone: lower a limit, add a step or a part, name files to read |
| `.claude/foreman.local.toml` | You, in this project. Keep it out of git, or it counts like the one above |

In a linked worktree the files of the main checkout count, so a change to the project's file takes effect once it is there, and can't
be tried on a branch. What only you may set is ignored in the project's file, with a note: `[machine]`, `[context]`, `[agents]`,
`[subscription]`, `[cost]`, `[computers]`, `[[screens]]`, `ignore` under `[quick]`, `[links]` and `[after_landing]`, whose words would come before Claude as things to do. Under `[open]` the
project's file may choose among Zed, VS Code and its like, the JetBrains IDEs and Android Studio, and counts only where you set nothing.

```toml
[machine]                       # only in ~/.claude/foreman.toml
share_gb = 72                   # for all jobs together; without it, three quarters
cores = 12                      # for all jobs together; without it, all there are
wait_minutes = 10               # how long a job waits for memory and cores that something else uses; 0 for not at all, but for a Mac that is short of memory
leaves_running = ["sccache"]    # may go on in the background after a job

[limits]
minutes = 180                   # the longest a job may take
[limits.break]
gb = 6
minutes = 10

[kinds]                         # which results a kind of work needs
code = ["quick", "review", "full"]
data = ["quick", "review", "second_review", "full"]
# kinds and steps of your own: see "Kinds and steps of your own"

[full]
parts = ["docs", "tests"]       # full checks that run in parts: --part docs

[quick]
parts = ["lint", "scans"]      # quick checks by name: --as quick --part lint
ignore = ["specs/", "**/*.md"] # files whose change does not make the quick checks older

[handoff]
read = ["process/rules.md"]     # named on the page, for a session after a compaction

[release]
how = "docs/releasing.md"       # the file of the project that says how a release is made, see "Releases"

[context]
tell_at_percent = [40, 50]      # when the session is told how full its context is

[agents]                        # after how long without a sign of life the session is told
silent_minutes = 20
waiting_minutes = 45
watch_seconds = 240             # how long an agent watches a job before it is let go; 0 for to the end
workers = [120, 250]            # thousands of tokens at which the workers compact, each 67 or more; [] for none
without_notes = ["newcomer"]    # types of agent that get none of what earlier ones left on their piece, and are not asked to leave anything; without it, none
full_percent = 70               # how full an agent's context is when it is reminded to keep a note, and shown in another color

[background]
on = false                      # whether sessions may start workers that go on in the background
until_percent = 90              # none is started once a usage limit is used this far
# program = "/path/to/claude"   # where Claude Code is, if it is not found by its name

# [workflows.code]              # steps that a kind of piece goes through by itself; see "Pieces that go by themselves"
# steps = ["build", "quick"]    # each needs run or command under [steps.<name>], and may have if_failed and counts_as

[subscription]
tell_at_percent = 85            # how much of a limit of yours may be used before a session is told
wake = true                     # whether a session that a limit cut off goes on once the limit has started anew

[cost]                          # only in ~/.claude/foreman.toml, where Claude is billed by use
dollars_a_day = 50              # you and the session are told once this is reached; without it, no budget
dollars_a_month = 800

[links]                         # false leaves it out of foreman; to turn it off, see "Turning the ledger or the reviews off"
ledger = true
reviews = true

[computers.windows]             # only in ~/.claude/foreman.toml; foreman computer add writes the first two lines
ssh = "winbox"
program = ".claude/foreman/there/foreman.exe"
free_disk_gb = 10               # how much of its disk has to be free for a job to go there; 0 for no matter how much
worktree_folders = false        # true gives each worktree a folder of its own there
low_priority = false            # true has jobs there give way to whatever else runs
# run_in and stop_with: see "Jobs in a container there"

[[screens]]                     # only in ~/.claude/foreman.toml: a tab for a program of yours
name = "Git"
command = ["lazygit"]

[open]                          # programs to open files with, see "Opening files"
editor = "zed"
[open.with]
"*.md" = "code"

[worktrees]                     # names of more folders that build tools make and git ignores
build_folders = ["out"]

[after_landing]                 # what the session is reminded of after every landing
do = ["Close its tickets"]
```

### Seeing what is set

`,` in foreman's view shows the settings of foreman, the ledger and the reviews on one page. It begins with what somebody set, each with
whose word it is: **you, everywhere**, **this project, for all**, or **you, in this project**. The selected one says what it does and what it
takes the place of. `a` adds all that is as it comes, `/` searches, and `o` opens the file at that line.

Enter changes the selected one. You type or pick the value, and Tab says for whom it is to count: that picks the file. Before anything
is written you see the lines that go and those that come, and only a `y` writes them.

![Changing a setting: the line that goes, the line that comes, and the question whether to write it](../../../docs/tour/settings-change.svg)

- Nothing else in the file changes: comments, order and spaces stay.
- What the tool would not take is refused there, in its own words, such as a program that a project's file names.
- A file that was changed meanwhile is left as it is.
- An empty value, or `not set`, takes the setting out of that file.
- **Colors and layout** are one line for each tool, `looks`, which says how many are set. You change them in the tool's
  `view.toml`: see [Colors](#colors).
- Some others are more than a line too, such as the tabs of other programs: write those in their file, which `o` opens. The ledger's own three
  options are kept by Claude Code, and `/plugin` there changes them.

At the end stands what does not count: a name that no setting has, or what a project's file may not set. The page is for you; no
session or agent gets it from foreman. `ledger-pane settings` and `adversarial-review settings` print the same for each alone.

### Giving your settings to a project, or to another computer

**To the project:** press `g` on the page with the settings. It lists what you set for yourself and the project does not say yet. Tick
with Space what everybody in the project should have, and press `g` again. You see the lines first, and after your `y` they stand in the
project's `.claude/foreman.toml` and `.claude/adversarial-review.toml`. Nothing is committed: look at them, and commit them as any
other file.

**To another computer:**

```sh
foreman settings --export settings.toml   # here: what you set for all your projects
foreman settings --import settings.toml   # there: shows what would change, and writes it after your y
```

- **What always stays with you:** programs and commands, places outside the project, what agents may do by themselves, costs, looks,
  what is for one computer, and all that Claude Code or the ledger keeps. The list says of each why.
- **What is in your own words,** such as a checklist, a reminder, a name or a path, could hold anything. In the page you read it before you tick it; the
  file gets it only with `--with-words`.
- Whether a setting may go is decided for each one in the program, and not by looking for what seems private. A new one stays until
  somebody has decided that.
- A file that you import can set no more than that either, whoever made it. One that exists is never overwritten by an export.

### Let Claude help you decide

Texts to paste into a Claude session in your project: for the [settings](#settings-that-are-worth-it), for
[a plan](#a-plan-you-keep-in-a-document) or [notes](#notes-you-keep-elsewhere) that you keep elsewhere, and for the
[views](#views-and-editors-as-you-like-them). To set up foreman, the ledger and the reviews together, or to see why
something does not work, there is [another](../README.md#let-claude-help-you-set-them-up).

#### Kinds and steps of your own

How many steps a piece of work needs follows from what a mistake would cost. foreman knows five kinds of work (`code`, `data`, `platform`,
`spec`, `chore`) and five steps (`quick`, `review`, `second_review`, `system`, `full`). You can add both:

```toml
[steps.design]
done_by = "report"              # the session says that it is done and names the report, which has to exist
lasts = true                    # still counts once the code changes; without it, it gets older with the code

[steps.newcomer]
done_by = "agent"               # an agent of this type worked on the piece and reported
agent = "newcomer"

[steps.fuzz]
done_by = "job"                 # foreman run --as fuzz passed

[kinds]
format = ["design", "quick", "review", "second_review", "newcomer", "full"]
```

A piece is then started with the kind `format`, and its page and the view show what it still lacks, in this order.

- **What was only said never looks like what was seen.** A step by report reads "said to be done", with its report: a file of the project, a
  review, or a decision in the ledger.
- **When a later step begins while an earlier one is lacking,** or the piece is merged into its wave without it, the session is told once. Nothing is
  held up by it. A step can be left out for one piece, with the reason, which you see.
- **The project's file may add kinds and steps, and never take one away** or change one of yours. To put one in between, it names all steps
  of the kind in their order.
- **An own step belongs to a piece,** not to a wave.
- **An agent's step counts for the code that the agent began with.** What changed while it worked makes the step older, also what the agent wrote
  itself; for an agent that writes, `lasts = true` may be right. One that failed or was stopped has not done it. An agent that is woken for
  a second look does not renew its step, since Claude Code passes on only one report of an agent: start another, or have the session say why the step
  still holds.
- An agent that a step asks for may also be under `without_notes`, as someone new to the project should be.

#### Settings that are worth it

```text
Help me decide how to configure the foreman plugin for this project and for me. Change nothing until I say
yes to the exact text.

First find out, without asking me:
- Read the plugin's README.md: it is in the folder this plugin was started from, or in the newest version's
  folder under ~/.claude/plugins/cache/*/foreman/. Suggest only settings that are named there.
- Run `~/.claude/foreman/bin/foreman settings` in this project. It prints what is in force, and a NOTE for
  each setting that was not understood or not allowed. If the program is not there, ask me to type
  /foreman-terminal first.
- Look at this computer: how much memory and how many cores it has, and what usually runs beside Claude.
- Look at this project: how it is built and tested, which checks run before something lands and whether they
  have parts that run by themselves, how long they take and how much memory; which tests break something on
  purpose or could run away; whether a compiler cache or another build server is used; which files no quick
  check looks at, such as documents; which documents a coordinating session has to know, such as its rules;
  how work lands: merges, squashes, waves; whether a plan of the work is kept in some document; and how a release
  is made, and whether a document says so step by step.
- See whether the ledger-pane and adversarial-review plugins are installed and how new they are, and whether the
  project uses beads, or tickets of another tracker that the ledger holds.
- See which editors are installed, and which kinds of files this project has that I would read or change.

Then tell me in a few lines what you found, and ask me only what you cannot know, such as:
- what else I need this computer for while agents work, and so how much memory jobs may take;
- what I always want done after something has landed;
- how long an agent may be silent before I want it looked at;
- whether Claude is billed here by a subscription or by use; then how much of my subscription's limit may be used
  before a session is told, or whether I want a budget in dollars for a day or a month;
- with which program I want each kind of file opened from the view, such as documents and each language of code;
- whether I use both the ledger and the reviews, or want one of them turned off or only left out of foreman;
- whether there is another terminal program that I would like as a tab in foreman's view;
- whether jobs should run on another computer of mine, such as for the tests of another system, and what else it is used for;
- whether I run several chats in this project at once: then have me name each with /rename, as the view goes by that name;
- whether I work with others here, who would get the project's file too.

Then go through the settings that matter here, one at a time, the most useful first, and leave out the rest.
For each say in plain words what it changes for me, what it costs or risks, and what you recommend and why.
Say so where the default is right. Consider at least: the memory and the cores for all jobs, what may go on in
the background after one, the limits for tests that break something on purpose, the parts of the quick and
of the full checks, the files whose change does not make the quick checks older, the results that each kind of work needs,
whether this project has kinds of work or steps of its own (see "Kinds and steps of your own"), whether sessions may start workers
in the background (see "Workers in the background") and whether pieces go through their steps by themselves (see "Pieces that go by themselves"; both use
up my limits without asking me, so recommend them only with that said, and propose a workflow from the commands and types of agent that you found), the document that says how
a release is made (offer to write it with me where there is none), the
files on the state page, the marks at which the session is told its context's size and an agent is reminded to keep a note, the
sizes at which worker agents compact, how long an agent watches a job before it is let go, the mark for my subscription's limit and whether a session that it cut off goes on by itself afterwards, or a budget, the editors to open files with, and
the follow-ups after a landing. For another computer also: how much of its disk has to stay free, whether each worktree
gets its own folder there, whether jobs there give way to other work or run in a container. Adding the computer is
mine to do: give me the line with `foreman computer add` to type in a terminal.

At the end show me the exact lines for each file, and why they go there: ~/.claude/foreman.toml for me in every
project, .claude/foreman.toml for everybody in this project (it can only ask for more care), or
.claude/foreman.local.toml for me in this project only, which has to stay out of git.
- Write them only after my yes. Keep what is in the files already.
- Propose the lines for CLAUDE.md that tell a coordinating session to use foreman here: this project's own build
  and test commands behind `foreman run`; which of them take more than five minutes and are handed over with
  --then and notes; that exit code 75 means the job still runs, and is no result; that what a pull request has to say, and what stays owed, is kept with foreman's tool
  follow_up when it comes up; that a `claude -p` or another program that is left running for a piece is named with
  `foreman worker add` and its piece, without which it is not on my board; and, where the work takes many waves, that its plan is kept with foreman's tool
  plan, with begin said of a row when it is taken up and built once it has only to land. They too are written only after my yes.
- Permissions in Claude Code's settings.json are for me to add by hand. Show me the two lines that let agents keep and read
  notes, from the part "What agents leave behind" of the README. Never propose a rule for `foreman run`
  with a * before the command: that would allow any command.
- When all is in place, run `foreman settings` again, and tell me of every NOTE and whether each value is the
  one we meant.
Start no job and no piece of work.
```

It reads your project and asks a few questions. It costs what any such chat costs.

#### A plan you keep in a document

This one moves it into foreman. Paste it into the session that coordinates the work, as the plan goes with that session:

```text
Help me move the plan of this work from its document into foreman. Enter nothing and change no file until I
say yes to what you show me.

First read, without asking me:
- the sections "The plan" and "Notes that outlast a compaction" in the foreman plugin's README.md, in the folder it was started from or in the newest
  version's folder under ~/.claude/plugins/cache/*/foreman/, and what your tools `plan`
  and `follow_up` take;
- the document that holds the plan. If you are not sure which one it is, ask me;
- what git, the tracker and the ledger say of the same work. Where the document disagrees with them, tell me
  and do not choose by yourself.

Then sort what the document holds, and show me:
- What becomes a row: a piece of the work that is done or not, with a short label, a title, its tickets or
  epic, what it comes after, what it may not run beside, the decision of mine that it waits for, and one line
  on why it comes now or was put off. Make groups where the document has them, one level deep.
- What is finished already: with the day it was done (done_on) and its pull request or commit. Leave out the
  day only if nothing tells it, and say so. Do not guess one.
- What is still owed and belongs to no row, such as a promise or a gap left on purpose: it goes into foreman's
  notes, with the tool `follow_up`, action owe.
- What stays in the document: rules, rulings, reasons longer than a line, and consequences we accepted. Name
  the sections. foreman is not the place for them; a row can link to them.
- What fits nowhere, or is out of date.

Ask me what you cannot know: which open tickets that no row has belong into one, and of which rows the scope is
complete, so that they may be done by themselves. If you are not sure of a row, do not call it complete.

After my yes:
- Enter all of it in one call, with the finished rows. Then show me the plan, and compare it with the document
  row by row: how many there are of each state, and every difference.
- Write `foreman plan --markdown` into a file only where I say, and `foreman plan --export` beside it if I want
  that, so that the plan can be read without foreman and is not lost with this computer.
- Leave the old document as it is. Propose what to take out of it once the plan has gone through a landing and I
  am content, and do that only when I say so.
```

#### Notes you keep elsewhere

For a session that wrote down in a document what it must not forget. Paste it into the session that coordinates the work:

```text
Help me move the notes of this work into foreman. Enter nothing and change no file until I say yes to what you
show me.

First read, without asking me: "Notes that outlast a compaction" in the foreman plugin's README.md, in the newest
version's folder under ~/.claude/plugins/cache/*/foreman/; what your tool `follow_up` takes; the state
page; and the document with the notes. If you are not sure which one it is, ask me.

Then sort what it holds, and show me each with its words:
- what a pull request still to come has to say, with its piece or wave: action pr_point;
- what is still owed, a promise or a gap left on purpose: action owe, with its piece or wave where it has one;
- what is to be done after a landing or once a question is answered: action add, with when;
- what is over, by git, the tracker or the ledger, and by which of them you know it;
- what is a rule or a reason and belongs in a document of the project, and what is a question for me, which goes into
  the ledger.
Where something could be two of these, say so and ask me. Leave nothing out without telling me.

After my yes enter them, run `~/.claude/foreman/bin/foreman notes`, and compare it with the document: how many there are
of each kind, and what is missing. Leave the document as it is until I say otherwise.
```

#### Views and editors as you like them

For the looks of foreman's, the ledger's and the reviews' terminal views, and the programs that files open with:

```text
Help me make the terminal views of foreman, ledger-pane and adversarial-review look and work the way I like. Change
nothing until I say yes to the exact lines.

First find out, without asking me:
- Read "Colors" and "Opening files" in the foreman plugin's README.md, in the newest version's folder under
  ~/.claude/plugins/cache/*/foreman/.
- Print what is in force with --looks, for each program that is there: `~/.claude/foreman/bin/foreman view --looks`,
  `~/.claude/ledger-pane/bin/ledger-pane view --looks` and
  `~/.claude/adversarial-review/bin/adversarial-review view --looks`. Use only the names that are in there.
- Run `~/.claude/foreman/bin/foreman settings` for the editors, and see which editors are installed and which kinds of
  files this project has.

Then ask me only this, one at a time:
- whether my terminal is light or dark, and whether its own colors should be kept;
- what is hard to read or to find in the views today;
- whether the details should be beside the list or beneath it;
- which program I want for documents, for each language of code that you found and for anything else, such as Rust in
  Zed and Kotlin in IntelliJ IDEA or Android Studio, and whether for all projects or only this one.

Then show me the lines for each file, the same choice in all three where they have the same name:
~/.claude/foreman/view.toml, ~/.claude/ledger-pane/view.toml and ~/.claude/adversarial-review/view.toml for the looks;
[open] in ~/.claude/foreman.toml for the editors, which the ledger's view goes by too, and [pane] editor in
~/.claude/adversarial-review.toml for the reviews. Keep text readable on its background, and let what waits for me stand
out from the rest.

Write them after my yes, and keep what is in the files already. A change of the looks shows at once in an open view, so
have me look, and go on until I am content. Then have me press o on a row that names a file, to see that the right
program opens.
```

## Notes that outlast a compaction

The session that coordinates the work keeps them with the tool `follow_up`, as it learns them:

- **Points for a pull request,** of a piece or a wave. When the wave is to land, it gets all of them in one call, by piece. They leave the
  page once the work has landed.
- **What is still owed:** a promise, or a gap that was left on purpose. It outlives its piece, stays on the page and in the view, and
  ends only when somebody says why.

A note is kept as it was written; a correction is a new one in its place.

| Command | |
|---|---|
| `foreman notes` | Prints what is owed, the points for pull requests still to come, those of work that only another computer's record has, and the lines for you |
| `foreman notes W-12`, `foreman notes <wave>` | The points for the pull request of that |
| `foreman notes --export` | All notes of the project as text, such as for another computer. The same notes give the same text |
| `foreman notes --import <file>` | Takes such a text in. What is there already stays as it is, except that what was settled or corrected on the other computer ends here too |

Nothing is written into your project or sent by itself.

## What agents leave behind

An agent forgets all it knew when it ends, and may be stopped at any time. foreman keeps with each piece what its agents left:

- **handover:** the notes with which one handed a job over;
- **status:** what one wrote on the way, before a long step, after a long search or as its context filled up, with `foreman note`;
- **report:** the report with which it ended;
- **last words:** for one that ended without a report, the last things it did and said, taken from its transcript. It did not
  write them for anybody.

You read them on the piece's page in the view, where Enter shows one whole, or with `foreman notes W-12 --agents`.

**The next agent starts with them.** When an agent starts on a piece, foreman adds a few lines to its task: how to keep a note, and in
full the notes that no later report has settled, marked as an agent's words that it has to check and that approve nothing.
At most 8 KB are added, so that its context stays free for the work. Older ones and
reports are only named. The added part says that it is from foreman. An agent whose task names no piece, nor its
folder, gets nothing, and none of its notes are kept. The agents of a workflow get
nothing either: Claude Code does not let their tasks be changed.

**An agent is reminded once as its context fills up.** It does not see how full it is, and its summary may leave out what it found.
So at 70% (`full_percent`) foreman puts a line into the agent's own conversation, with how full it is and when that was, and
again each time that it fills up after a compaction. Your session is not woken by it. Whether a note comes of it is up to the agent.
There is no reminder for an agent that works on no piece, for a reviewer, for the types in `without_notes`, or as long as
`/foreman-terminal` was never typed, which puts the command for notes there. Nor is there one for an agent whose task foreman
added nothing to, and which would take the line for foreign: the agents of a workflow, and those that were at work already when the
session began to coordinate. Workers in the background get none either: foreman does not know how full they are.
If your Claude Code cannot do it, there is just no reminder.

**A reviewer gets none of it.** The agents of an adversarial-review, and those that they start, are given no notes and are not told that
there are any, even where their task or folder names the piece: a review is worth something because it does not know what the writer
thinks. Their reports are not kept as notes either, so a second reviewer does not learn of the first.

| Command | |
|---|---|
| `foreman note <text>`, `foreman note --file <file>` | Keeps a status on the piece whose worktree this is, or with `--piece W-12` on that one. Anywhere else it is refused without `--piece` or `--wave`. At most 24 KB |
| `foreman notes W-12 --agents` | Prints all notes on a piece or a wave, the newest last |

So that agents are not refused, you can allow both in Claude Code's permissions. Neither runs another program:
`Bash(~/.claude/foreman/bin/foreman note *)` and `Bash(~/.claude/foreman/bin/foreman notes *)`.

A command does not know which agent runs it. A note is said to be by the agent at work on the piece, and where several are, by one of them.
All of it is in foreman's record on your computer, and nothing in your project. foreman deletes no note by itself;
[you can](#cleaning-up).

## What Claude gets

Five tools: `state` (the page, one piece, all tasks that a piece was given, or a search in what is done), `piece` (start, change, drop), `follow_up` (what
to do later, [notes](#notes-that-outlast-a-compaction), and approvals that stand), `plan` (its rows, and what is next) and `compact`. An agent can only read the state. No tool can retire work, answer
a question for you, end an approval or take over a session's work.

Your answers are on the page in full after each compaction, and always where they stand for good or a piece waits for them. In
between only their questions are named, since the session knows them.

The page also says when a newer foreman is installed than the one that this chat runs, so that the session can ask you to type
`/reload-plugins`.

**What counts as your approval** comes only from the ledger, word for word, and says who answered: you, Claude recording it from
the chat, or nobody, when the question closed by itself.

**Fewer empty wake-ups.** When an agent stops only to wait for its own build, Claude Code wakes the session with a fixed notice.
foreman holds back that notice and nothing else: whatever an agent says in its own words gets through. If an agent then
stays silent too long, the session is told. One that had handed in, and that only the end of its own shell woke, counts as over again
instead, and nobody is told.

**Agents that run out of room.** Each agent's line on the state page says how full its context is and at which size it
compacts, where that is less than its model's window, and how often it did: `context 88k, compacts at 117k (75%), compacted 2×`. The
sizes are those of the moment at which the session asks for the page, or gets it after a compaction or with work that it takes over. Where
Claude Code gives none for an agent at that moment, as for one of the session before, it says `context not known`, and no older size. No session is woken because an
agent's context fills up: the agent [is reminded to keep a note](#what-agents-leave-behind), and goes on. Only when one was
compacted for the third time does the session that started it get a message, once, with what has changed in the worktree since the agent began, so that it can give the
rest to a fresh one. That does not count for workers in the background, of which foreman knows no compaction. What each
had at its end stays in what happened (`e`).

- **Workers that compact at a size of your choice.** A session that coordinates work can start agents of the types
  `foreman:worker-120k` and `foreman:worker-250k`, or of the sizes you set. The Agent tool itself takes no such size.
- **Your own agent files** count too: foreman reads `autoCompactWindow` in `.claude/agents` and `~/.claude/agents`. Claude Code
  compacts about 33,000 tokens *before* that number, and takes none below 100,000. For an agent that compacts at 150k, write `183000`.
- **What an agent's summary keeps.** foreman has it keep the task word for word, the piece, the changed files and why, what did not
  work, and what is left. With the tool `compact` and an agent's ID, the session adds words of its own for that agent.
- Nobody can have an agent compact at once: Claude Code has no way to.

## What is kept, and where

All on your computer, in `~/.claude/foreman/`: the record (`foreman.db`), the sums of [what work costs](#what-work-costs) (`spent.db`), logs, the program
and the view's colors. Nothing is sent anywhere. The record also has what agents wrote and said last, so whatever they
quoted, such as a key in a command, is in it. foreman never fetches, commits, or touches your files, index or branches.

### Cleaning up

What Claude reads stays small by itself, as finished work is not on its page. The files grow, most of all by what jobs
print: a few MB on a busy day. **foreman deletes none of it by itself.** Press `h` in the view and then `D`:

- It lists what finished work left behind, with how much it is. Space picks a line or leaves it, and on the last line it changes
  how long ago the work has to be finished; at first that is more than 7 days.
- `s` saves a copy of the project in your home folder, and `d` deletes what is picked, after you say yes.
- **Of each piece one line stays:** its name, tickets, branch and commit. So does what its agents cost, and how long and
  with how much memory each command ran last, by which foreman judges the next one.
- **Work that is not over is never touched**, nor a finished piece that you have not acknowledged or that has an open flag or
  something still to be done. Nothing in git, in your tickets or among the reviews changes.
- `The whole project` deletes all that foreman has of it, once nothing in it is open and no chat is. The sums of what it cost stay,
  since your budget is for all projects.

Only you can delete, and only there. `foreman clean` prints the same list, for a script or for Claude, and deletes nothing.

### A project in one file

| Command | What it does |
|---|---|
| `foreman export` | Writes all that foreman has of this project into one zip in your home folder, or into the file you name. `--logs` adds what jobs printed |
| `foreman import <file>` | Takes such a file in, for the project whose folder you are in, also on another computer |

It is a backup, and a way to another computer. An import is refused where foreman has work of the project already: two histories are
not put together. What was at work comes in as ended. The ledger, the reviews, your settings and the sums of what work costs are not in it.

**Keep the file out of git.** It holds what agents wrote and which commands ran, and so perhaps a key.

To remove it: `claude plugin uninstall foreman`, and delete that folder if you do not want its history.

[DEVELOPMENT.md](DEVELOPMENT.md) is for working on the plugin itself.
