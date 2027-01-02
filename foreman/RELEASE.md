foreman is for a Claude Code session that coordinates agents, and for you: it shows where each piece of work stands, and has builds and tests take turns within your computer's memory.

**In development.** This is the first version, and is marked as such: expect changes, and please [report](https://github.com/richATavail/ai-plugins-skills/issues) what goes wrong.

**New in 0.14.6**

- **Your session is no longer asked about a row of the plan that is over already.** What it is told of landed work is worded at the moment it is told. It is also no longer lost where you type `/reload-plugins` before that, or where another session takes the work over.
- **A piece can go on as often as you like.** Until now each new task was added to those before, until there was no room and it was refused. Now a worker gets the first task and the last one given, and can read the others. Claude is told to say again in the new task what still holds of those between.
- **Work that was taken out of the main branch no longer counts as landed again when git deletes its old commit.** And once it really is there again, your session is told.
- **A new piece can begin with any of its steps.** Until now the step that Claude named was passed over without a word, and the piece began with the first. A step that it does not have is refused, and so is one that only mends what another found.
- **A step is no longer promised more than it can read.** Where it was given only a part of what was found before it, it was sent elsewhere for all of it, though only a part may be kept there too. Now it is told to look there for what is kept.

After the update, type `/reload-plugins` in every open chat, and open the view anew. One that still runs the version before hands on all tasks of a piece at once, and refuses a new one that has no room beside them. Your settings and the record stay as they are.

**New in 0.14.5**

- **A worktree from which a job for another computer still has to be sent is in use.** It was listed as free while such a job waited for its turn, so you could delete the files that were still to be sent. Once they are sent, that job no longer keeps the worktree in use.
- **A step begins however long the findings of earlier steps are.** After a piece had been given another kind, a long finding of a step that it no longer had could stop it for good, with "the task is too long to be handed over so". Now the oldest of such findings are left out first, and the step is told where to read them, or to run the command again where its log is gone. It is also told where all of a report stands of which it gets only the end.
- **The state page gives no old size of an agent as that of now.** After `/foreman take`, or where Claude Code did not say how full the agents are, the page showed the size that was told last, as if it were that of the moment. Now it says `context not known` of every agent whose size it does not have at that moment, such as one that has only just begun, or one that the session before had started.
- **A wave that Claude starts with two different names is refused,** and nothing is written. Until now one of the two was dropped without a word, and the wave could not be found by it later. An empty field counts as not given.

After the update, type `/reload-plugins` in every open chat, and open the view anew. Until then they go on as before: a view that is still open can list a worktree as free from which files still have to be sent. Your settings and the record stay as they are.

**New in 0.14.4**

- **When memory runs out, one job is stopped at a time.** A `break` job goes first, and else the one furthest over what it expected. Until now two could go in the same moment, or none where a small job ran beside a large one. Only while foreman's record cannot be used, as on a full disk, can it still be several.
- **A chat that an update left behind says what to type.** After some updates foreman does not work in an open chat until you type `/reload-plugins` there, and until now most of that failed without a word. From this version on a chat that coordinates work tells you so once, `foreman run` says that your command was not run, and an open view asks to be opened anew. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md#install).
- **A job that names no piece counts for a piece only in that piece's worktree,** or in a reviewer's copy made for its review. Anywhere else, such as in the main checkout or a clone, it runs for no piece, says so, and cannot be handed over with notes: give `--piece` there. Until now foreman went by code that looked the same, so a job could be refused for a piece that nobody had named, or count for it. `foreman note` goes by the same rule.
- **Your session hears soon when a step stands still for a forgotten command.** Where a worker in the background ended with `passed` or `failed` and a command of it still runs, the session is told after a minute, and no longer only after 20 minutes of silence. The step still waits until the command has ended, since it may be a build that works.
- **A job that starts many short programs, such as a large test suite, now counts with the cores it really used.** Until now it counted with hardly one, so too many ran side by side. Each is measured anew the next time it runs, and after that such jobs may wait longer for each other. On Windows it is as before.
- **A job with `--on` and a name that is none of your other computers now waits for memory and cores like any job here,** since its command runs here, and it can be the one that is stopped when memory runs out. So it may begin later than before.
- **A job for another computer never runs on this one instead.** Where you take that computer out of your settings before the job begins, it is refused, and says so.
- **A job that waits because of other programs says what it needs:** memory, cores or both, and how much of it has to be free. Where that may be only foreman's guess, it says so, and `--gb` tells better. Until now it said that the computer is busy, and at most how much memory the job takes.
- **The message on handed-over jobs says of each its number, how it ended and on which code.** It now also says where a job that had waited began with files changed though all had been committed, or the other way round; of files that were changed already it cannot tell. Notes that are the same, or only had lines added at their end, come once. Jobs that the session stopped itself are left out, unless one of its agents may have stopped them; `foreman notes W-12 --agents` still shows all notes.
- **A chat whose start foreman missed catches up by itself,** as where foreman's record was busy just then. Until now it could hear nothing of its agents and jobs until Claude used foreman.
- **foreman no longer says that all is done that an approval names.** It said so of "Build W-01 to W-04" once those two were done, though W-02 was open. Now it says which are done, and that only you can say whether the approval is for more.
- **A job that you stopped says so.** Where its runner was gone before it could write that down, the job was shown as "cut off" or "given up".
- **A command in a reviewer's copy no longer takes the place in line of the same command in the piece's worktree,** and your session is no longer told to take that one back.
- **A new piece that Claude starts with an ID of its own choice is refused,** since foreman gives the IDs. Until now it got another ID, and an agent could be sent to a piece that was not there.
- **The box with the keys, `?`, says which version of foreman this is.** Until now only the whole help did, behind a second `?`.
- **It comes with ledger-pane 3.15.3.** In foreman's Ledger tab, an answer that Claude filled in itself no longer stands as your decision, and what you write in a question dialog in place of picking, or as a note beside an answer, is kept. For that the plugin ledger-pane has to be updated too. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/ledger-pane/RELEASE.md).

After the update, type `/reload-plugins` in every open chat, and open the view anew. A job that runs already still goes by the old rule, and while one of those runs, two can still be stopped. Your settings and the record stay as they are.

**New in 0.14.3**

- **On a Mac with a sixth or more of its memory free, no job is stopped any more because the computer is short of it.** macOS may go on warning for minutes after a large program has ended, and that alone stopped jobs. Now one is stopped only when less than a sixth is free, and macOS has also warned for ten seconds or calls it critical. While it is so short no other job begins, whatever `wait_minutes` says. The limit of each job, and that of all together, are the same as before.
- **Close views that you opened before foreman 0.5.0 and never closed.** One in which the ledger or a review was opened, and left open, holds more memory by the hour: one had reached 12 GB after five days. Later versions do not do that.
- **An agent that handed in, and that only the end of its own shell woke, is no longer told of as silent.** It counts as at work while it gives signs of life, and as over again once it has been silent for too long. One that was given something new is told of as before.
- **A standing approval is marked as done also where it names a closed `bd` ticket** that is on no row of the plan.
- **Counts read right:** `2 processes`, and `1 more line`.

After the update, type `/reload-plugins` in every open chat, and open the view anew. A job that runs already still goes by the old rule. Your settings and the record stay as they are.

**New in 0.14.2**

- **It comes with ledger-pane 3.15.2.** Claude now sends the notification that a decision waits, since those that the plugin sent did not reach the phone. Your questions in the ledger go only to a session that you use, and no longer to a worker in the background. What such a worker is told to do is no longer recorded as your answer to a decision. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/ledger-pane/README.md#being-told-on-your-phone).
- **A step ends once its worker wrote `passed` or `failed` as its last line** and nothing of it runs any more, also where its report asks something or Claude Code still calls it working. Until now the piece could stand still there. A worker that stopped without that line, and that Claude Code calls working, counts as over after five minutes; how its step went is then not known. One that waits for a permission or an answer still waits for you.
- **A review that left findings is no longer shown as failed.** The board says `3 findings to judge`, and your session has them mended or settles them in adversarial-review. Once all are settled and the code is still the same, the piece goes on without another review. Where you named an `if_failed` for the review, findings are mended first, as before. A review with nothing open, whose reviewer looked at all of the change and found it ready, has passed, whatever the last word of its agent is.
- **A stopped piece goes on by the steps that its kind has now,** and keeps what was done of them. It can also go on with a step that only an `if_failed` names: that one gets what was found last, and then the piece is judged again.
- **Your session hears once of each step that did not pass,** also where the piece landed, was dropped, was stopped or went on past it before its steps said so: of a worker its report, of a review what it left open, of a command the end of what it printed. Of a command that was done again only the last time counts, and of one that the session stopped itself nothing is said. A piece that lands while a step runs ends its steps.
- **A worker's report is no longer lost** where a text was waiting to be given to it. It stays on the piece.
- **Fewer messages on jobs that were left without notes.** Your session is not told of one while the worker that ran it is at work or a step of the piece runs, nor if whoever ran it was at work as it ended and has reported since. Where foreman is not certain of that, it tells. A job that your session started itself is told of as its own, `Your job 41 of W-12 is over: quick checks, passed, 4 min · log …`, and one that you stop in the view once and not twice.
- **A job that is stopped for its memory says what held the most,** such as `rustc (5 processes) held 5.9 GB`. Where that was mostly compilers and linkers, it says that it was the build and no test, as it seems, and what may help. The limits are the same as before.
- **A `--why` on a job that breaks nothing is no longer shown as a deliberate fault.**
- **Your session is no longer woken because an agent's context fills up.** The agent itself is reminded to keep a note of what it found, at the same 70% (`full_percent`). Only when an agent was compacted for the third time is the session told, once. How full agents are is asked anew for the state page. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md#what-agents-leave-behind).

After the update, type `/reload-plugins` in every open chat, and open the view anew. Your settings stay as they are, and the record gets new columns. An open chat with foreman 0.14.1 can go on with it, but shows findings to judge as a failed review, and may do a step that only mends twice: so reload all chats before a stopped piece goes on. You may get a late message on a worker or a check that ended before, and one for each agent at work that was compacted three times already.

**New in 0.14.1**

- It comes with ledger-pane 3.15.1. `/ledger notifications` says step by step what became of the chat's last notifications. They may still not reach your phone, though Claude Code says that they were sent; ledger-pane 3.15.2 mends that. `/ledger decisions` shows on the phone what waits.
- **Jobs that nobody wants any more no longer pile up.** Whichever session ordered a job can now stop it, also a worker, and so can the session that coordinates that worker. Until now only the one that coordinates the piece could. `foreman stop 81 82 83` stops several, and a session that orders the same again is told of those of its own that still wait.
- **Each job shows its number in the view,** so that you and Claude can name the same one.
- **The Jobs box shows five at once,** those that run first, and leaves the boards their room. Go down in it for the others.

After the update, type `/reload-plugins` in every open chat, and open the view anew.

**New in 0.14.0**

- **For when you are away from the computer:** with ledger-pane 3.15.0, which comes with this, `/ledger decisions` prints the open decisions in the chat, and your phone tells you when one waits. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/ledger-pane/README.md#on-your-phone).
- **`/foreman notifications off`** turns those notifications off in all your projects, and `/foreman notifications on` turns them on again. Both work from the phone.

After the update, type `/reload-plugins` in every open chat, and open the view anew.

**New in 0.13.1**

- **Workers in the background start where Claude Code lies in your own folder,** as its installer has it in `~/.local/bin`. foreman 0.13.0 did not take it from there. In a chat of a terminal it found another way, and in a chat inside an editor it did not: such a start said only that Claude Code "did not say yet whether it began", nothing came of it, and the piece was not free any more. foreman now takes `claude` from the search path, and looks where it is usually installed too, since an app that is opened from the Dock has a short one.
- **A start that fails says why at once.** One of which nothing can be learned for five minutes is told of, with the reason, and its piece is free.
- **Ready to merge means that the code as it is passed every step.** In 0.13.0 only the step that had failed was done again after a mend, so a mend for the full checks was not reviewed. Now a check or a review is done again wherever the code is another than the one it saw, whoever changed it: a step that mends, a reviewer, or you by hand. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md#pieces-that-go-by-themselves).

A worker that hangs since 0.13.0 is told of soon after the update, and can be stopped with `x`. After the update, type `/reload-plugins` in every open chat, and open the view anew. The record gets a new column.

**New in 0.13.0**

- **Pieces go through their steps by themselves,** if you say so. In your own settings you name the steps of a kind of work, such as build, check, review and full checks, and what does each: an agent or a command. foreman starts one after another, reads how each ended, and has what a check or a review finds mended once. The session is told when a piece is ready to merge, or when it needs a look. foreman merges nothing. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md#pieces-that-go-by-themselves).
- **Workers in the background** belong to the project and not to a chat: they go on when the chat that started them is compacted, restarted or gone. foreman starts them itself, so nobody has to report them. Enter on one opens it, and the board says when it waits for you. This is off until you switch it on. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md#workers-in-the-background).
- **Releases in the plan:** press `t` on a row to put it into a release. The plan shows how far each release is and what it still needs, `c` settles its list, and after that a session has to ask you before it changes it. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md#releases).
- **A plan can be renamed,** with `r` in the plan or by the session. Rows that came after you approved it are marked `new`, and one line above the plan says so, in place of a note on every row.
- **The board says what a session waits for** also while its turn is still open, such as a long command that runs in the background.
- **A worker on no piece** is named as that, and `foreman worker move 3 W-12` puts it on one.

Workflows and background workers use up your limits without asking for each step. No worker is started any more at 90% of a limit, or at what `until_percent` says. Both have been tried by hand on macOS only.

After the update, type `/reload-plugins` in every open chat, and open the view anew. The record gets new tables. This version needs ledger-pane 3.14.0 for a worker's questions to stand in the topic of the chat that started it.

**New in 0.12.0**

- **Work goes on after a usage limit.** Near a limit, foreman asks the coordinating session to leave its next steps, and gives them back to it as a prompt two minutes after the limit has started anew. A session that the limit cut off is woken even if it left nothing, unless it has gone on by itself. The board says when, `stopped 14:10, wakes Dec 31, 13:02`, and `x` under "To be done" calls it off. The chat has to be open and the computer awake. `wake = false` under `[subscription]` in your own settings turns off that sessions are woken which left nothing. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md#when-a-usage-limit-is-reached).
- **A session can leave itself something for a time,** and gets it as a prompt then: ask it to.
- **Kinds of work and steps of your own:** a project names the steps that its work needs, such as a design, a try by a newcomer or a fuzz run, and foreman shows which are lacking. What an agent or a job did it sees by itself; what a session only says is shown as said, with its report. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md#kinds-and-steps-of-your-own).
- **Links in the ledger's text,** to files and web pages: see ledger-pane 3.13.0.

After the update, type `/reload-plugins` in every open chat, and open the view anew. The record gets a new table.

**New in 0.11.1**

- **`foreman computer add` works where the login shell on the other computer is nushell.** It failed there with ``The `uname` command doesn't have flag `-s` ``, since nushell has a `uname` of its own. Jobs on other computers are now tested with sh, bash, zsh, tcsh, fish and nushell as the login shell.
- **Two lines of jobs on one computer** were possible already, and the README now says how: add it twice, under two names and with two folders. A long job and small ones then run beside each other. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md#jobs-on-another-computer).

Nothing else changed. After the update, type `/reload-plugins` in every open chat.

**New in 0.11.0**

**Before you take foreman off another computer, update.** Up to 0.10.0 `foreman computer remove` deleted the folders `code` and `.claude` beside foreman's program there with all that was in them. In foreman's usual place only its own files are there. If you gave `--folder` a folder that you had already, yours could be among them. Now it deletes only what foreman made.

What Claude costs or uses, by `$` in the view:

- **Where the month went:** the budget with where the month would end at this pace, what the chats took themselves and what their agents did, by type, and all of it by model, project, piece, chat and day. `←` and `→` go to other months.
- **All chats on this computer count,** also those from before foreman and those that it does not watch: it reads the token counts in the files that Claude Code keeps. So `foreman cost`, the board and your budget show more than before. Nothing that was said is kept, and nothing is sent anywhere. Claude Code deletes those files after 30 days, unless you set `cleanupPeriodDays`; what foreman read by then stays.
- **Your company's own prices** are learned from what Claude Code writes at the end of a chat.
- **With a subscription** it shows each limit beside how much of its time is gone, and tokens in place of dollars.

[What it counts, and what it does not](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md#what-work-costs).

For sessions:

- **Lacking quick checks are named** as a review of a piece begins, and after a merge into a wave.
- **`without_notes` under `[agents]`** keeps types of agent apart that are to judge with fresh eyes: they get no notes of earlier agents, and none are taken from their reports.

In the view:

- **A standing approval says when all it names is done,** so that you can end it with `x`. foreman ends none by itself.
- **The settings show how to add a computer for jobs,** with the command to copy by `C`. The README now says too that there may be several, each with its own line of jobs.
- The titles of boxes are bold, as they were meant to be.
- In the ledger's tab, copy a whole thread or one message: see ledger-pane 3.12.0.

Mended:

- **A healthy job on a busy computer was ended,** and told as failed with exit code 1, where its runner got no turn for some seconds. That was seen on Windows, in all versions up to 0.10.0. If a job of yours failed so without a reason in its log, run it again.
- `foreman computer add` refuses a folder in which a program `foreman` lies already, such as another tool of that name. Before, it put that aside, and `remove` deleted it.
- `foreman computer remove` works where files of others lie in the folder there, and leaves them.
- After one slow look the view stood still for up to minutes.

After the update, type `/reload-plugins` in every open chat, and open the view anew. The record gets two new columns, and beside it comes a file `spent.db`.

**New in 0.10.0**

What work costs, where Claude is billed by use:

- **Earlier months are shown:** the board names the last month before this one, and `foreman cost` prints the last twelve. The month also shows in low and narrow windows.
- **More of the work is counted:** agents that go on after a chat's last answer, and what a chat used at its very end. So amounts rise a little, and a budget is reached sooner. Reviews were in the amounts already.

Jobs on another computer:

- **None starts there while its disk is nearly full:** under 10 GB free, nothing is sent, and foreman says so. `free_disk_gb` sets another number.
- **A folder there for each worktree,** with `worktree_folders = true`, so that pieces on very different branches do not undo each other's build. It takes more of the disk. `foreman computer clean <name>` lists the folders there with their sizes, and deletes those you name after your `y`.
- **In a container,** or whatever else you want around each job: `run_in` names the command that it is run with, and `stop_with` the one that ends it. [An example with Docker](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md#jobs-in-a-container-there).
- **Giving way:** with `low_priority = true`, jobs there leave the processor to whatever else runs.
- **What you set for a computer counts, or no job goes there:** foreman refuses, and says why, where it does not understand a setting or the foreman there is too old to know it.
- **A try for no piece:** `foreman run --try --on <name> -- <command>` shows how that computer does, and counts for nothing.
- The README now says [what git does there](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md#jobs-on-another-computer), and what it does not.

In the view:

- **`?` opens a window with every key of the screen you are on,** to press or to click. `?` once more shows the whole help. The keys at the bottom take a second line where one is too short, and `? all keys` and `q quit` are always there.
- **Open chats keep their order,** the one in which they began. Before, the lines of "Now" changed places as the chats worked.
- **The row of the plan stands right under a piece's title,** by its ID and its name, in a color of its own: `planned` in `view.toml`.

For sessions:

- A test that breaks something on purpose can say itself whether that was caught: its script prints `foreman-break: caught` or `foreman-break: missed`, and the result goes by it.
- The state page says when a newer foreman is installed than the chat runs, so that the session can ask you for `/reload-plugins`.

Mended:

- **On Windows the log of a job was empty where Git's own shell ran it,** as with a script. Whether the job passed was right.
- The log of a job with several commands (`--each`) lost the beginning of what each printed. The results were right.
- Right after you opened a page, such as the settings, it could be empty for a moment, and a key pressed then did nothing.
- `foreman computer remove` left a computer named in your settings where a comment stood beside its title.

To know: the new settings for another computer were tried by hand on Windows 11 and on Ubuntu 26.04, from a Mac, and those for a container with Docker on Ubuntu alone. Only your own `~/.claude/foreman.toml` can set them.

After the update, type `/reload-plugins` in every open chat, and open the views anew. The record gets a new column; chats that still run 0.4.0 or later can go on using it.

**New in 0.9.0**

- **Several chats in one project are told apart.** Once more than one coordinates work, each piece, plan and line of "Now" says whose it is, by the chat's name in Claude Code, and the line at the bottom gives each its own context and agents. `T`, or a click on the topic at the top, picks what the board shows: all chats, one chat alone, or another topic of the ledger. It changes only what you see. [More on it](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md#several-chats-in-one-project).
- **Write to one chat:** with a chat picked, `n` puts a question to that one, whatever topic it is in.
- **Enter shows all of a text that its row has no room for,** over the whole window, to scroll through: what happened, notes, what is to be done, approvals, reasons, and what a plan is about. Long lines of logs wrap.
- **A piece says which row of the plan it belongs to,** or that it is not in the plan. Enter on that line opens the row.
- **`>` and `<` move between the tabs of the ledger,** on the board and in the Ledger tab. `l` and `L` still do, too.
- **Watch workers that no chat started,** such as a `claude -p` that a session left running: `foreman worker add` names one, and it stands on the board with its last sign of life. The session is told when it ends or falls silent. [How to name one](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md#workers-outside-a-chat).
- **A session can compact itself in Zed too,** and in other programs that run Claude Code through its SDK. Where that fails, it asks you to type `/compact`.
- **A session without a plan hears whose plans the project has,** so that it does not begin a second one by mistake.

Mended after reports from use:

- The number of a usage limit says how old it is, and when the limit starts anew.
- What a job that is handed over prints says that its exit code means neither passed nor failed.
- A review counts for a piece only where it is of the piece's own work, not of a commit the piece began on.
- The events page lists everything that is wrong, and not the first alone.

To know: the compaction in Zed was tried through Claude Code's SDK, not in Zed itself, and workers were not tried by hand on Windows.

After the update, type `/reload-plugins` in every open chat, and open the views anew. Until then a chat with an older version may take a question that you wrote to another one. The record and the ledger get new columns; chats that still run foreman 0.4.0 or later can go on using the record.

**New in 0.8.0**

- **Run jobs on another computer.** `foreman computer add windows <its SSH name>`, typed by you in a terminal, puts foreman there after your `y`. A session then adds `--on windows` to a job: the files go there as they are, uncommitted ones too, and the result counts for exactly those files. The job goes on when the connection is cut, and `x` stops it as any other. `--bring <path>` fetches what it left. It works with Windows, macOS and Linux, needs SSH with a key, and installs nothing else. [How it works, and what an agent could do with it](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md#jobs-on-another-computer).
- **Pick colors and layout from a list:** `,` and then `c`, for foreman, the ledger or the reviews, or all three at once. You see them before anything is written, and only your `y` writes.
- **Copy text with the mouse:** drag over it, and it is copied when you let go, over SSH too where your terminal allows it. In a text field Shift with an arrow marks, Ctrl-C copies and Ctrl-X cuts. Only what is in view can be marked; `y` copies the whole of what is selected.
- **Edit your last message on a question,** with `e`, until an agent has it.
- **The board shows work without a branch of its own:** rows of the plan that are begun or built stand in the lanes too. Where a project has many topics, the top says how many and not all their names.

Mended after reports from use:

- **A chat that still runs is not called gone.** The view offered its work to others when only its plugin had lost touch. It now says that nothing is heard of it, and what brings it back.
- **After an update a chat says what to do.** Where it can no longer start its program, since the update took the old version's folder away, it names `/reload-plugins`. Before, it gave the system's bare error.
- Several chats that start together after an update no longer delete each other's copy of the program.
- On a very busy Mac a job could be refused, or taken for ended, because the system did not tell of its process at once.

To know about jobs on another computer: each takes about 7 seconds longer, one runs there at a time, Git LFS files arrive as pointers, and submodules stay empty. It was tried by hand from a Mac on a Windows PC; macOS and Linux as the other computer only by tests on one machine.

After the update, type `/reload-plugins` in every open chat, and open the views anew. The record gets new columns; chats that still run 0.4.0 or later can go on using it.

**New in 0.7.0**

**Some keys have changed.** `x` now ends whatever is selected: a job, something that is still to be done, or a standing approval. It was `k` for a job. `p` shows the plan (it was `g`), `s` the sessions (it was `p`), and `e` what happened (it was `s`). `j` and `k` move, as in the other two tabs. In the sessions `g` gives a chat's work to another. The keys of the ledger and the reviews are as before. `?` lists all.

- **See what the computer is busy with:** `m` shows the memory and cores that each Claude session, each job and every other program uses. It is for you alone; no session gets it.
- **A job waits while something else fills the computer,** such as a build that was started without foreman, but for 10 minutes at most. `wait_minutes` under `[machine]` sets another time.
- **See the project's worktrees:** `w` lists which are in use, which hold work that has not landed, and which are free, with their sizes. On a free one `d` deletes the build folders, and `D` the worktree. Both ask first and say what would go. Only you can do that, not an agent.
- **See and change the settings** of foreman, the ledger and the reviews on one page, with `,`. It says which file each comes from. Enter changes one: you see the lines first, and only your `y` writes them.
- **Give your settings to the project,** with `g` on that page, or to another computer, with `foreman settings --export` and `--import`. Programs, paths outside the project, costs and what agents may do by themselves always stay with you.
- **When memory runs short on a Mac,** foreman goes by macOS's own warning, stops one job at a time, and gives the computer ten seconds before another one goes.
- `?` says what each screen is good for, which version runs, and whether a newer one was installed since you opened the view. There is [a tour with pictures](https://github.com/richATavail/ai-plugins-skills/blob/main/docs/tour/README.md).

Mended after reports from use:

- An agent whose second report was refused no longer counts as at work for good.
- What a piece's agents left for the next one is kept from the reviewers of a review, so that they judge for themselves.
- That the session failed is said only once a second failure shows it.

New here and not tried by hand on Windows or Linux: the pages behind `m`, `w` and `,`. Their tests run there.

After the update, type `/reload-plugins` in every open chat, and open the views anew: one that is still open has the old keys. The record gets a new column; chats that still run 0.4.0 or later can go on using it.

The marketplace is now named `richatavail`; it was `plugins-skills`. If you have it already, nothing changes for you and updates go on under the old name. [How to change it](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/README.md#its-former-name) without losing your options.

**New in 0.6.1**

Mended after an independent review of 0.6.0:

- **Cleaning up no longer deletes a result that the session was not told yet.** In 0.6.0 that lost the result, and the session got no news from foreman any more. If it happened to you, this version mends that session too.
- **Projects stay apart.** `foreman wait` and `foreman hand` take only jobs of the project whose folder they run in. Of other projects a session hears only how many jobs there are, and no names, pieces or commands. You still see them all in the view.
- **A result that you look at yourself with `foreman wait` is told to the session too.**
- **An agent's report reaches the next agent** also when the record was busy as it came in.
- A command that itself ends with 75 gives 1, so that 75 always means that the job still runs.
- `--each` takes a list from a pipe again.
- Importing a project leaves a chat alone that you turned foreman on in.
- Before output is deleted, the view says so if the copy you saved does not have it. The question and the history say how much is deleted, and `foreman clean` lists the whole project too.
- **Ctrl-Z takes back only what you typed last,** also after Ctrl-A, Ctrl-E, Alt-B or Alt-F. Before, it took what was typed before that as well.
- A pasted line that begins with an invisible character and many spaces no longer ends the view.

After the update, type `/reload-plugins` in every open chat, and open the views anew. The record is the same as in 0.6.0.

**New in 0.6.0**

- **See what the session does now.** The board and the state page say what the session is working on, what of it still runs in the background, and which rows of the plan are begun or built and have only to land.
- **Agents leave notes, and the next one gets them.** `foreman note` keeps what is done, what is left and what was found. foreman adds the notes that still stand to the task of the next agent on the piece, marked as another agent's. If one ends without a report, its last words are kept. You read all of it on the piece's page, or with `foreman notes W-12 --agents`.
- **No agent sits waiting on a long job.** Every job runs on its own from the start, and `foreman run` only watches it. An agent gets it back after 4 minutes, with exit code 75 and the words that this is no result. It hands the job over as it runs, with `foreman hand`, or watches on, with `foreman wait`. If it does neither, the session is told of the result. If the agent is stopped while it watches, its job is stopped too. Your own terminal waits to the end. `watch_seconds` under `[agents]` sets another time.
- **Clean up what finished work left behind:** `h`, then `D` in the view shows how much there is of output, notes, results and closed plans, and deletes what you pick, after a copy if you like. One line for each piece stays, open work is not touched, and only you can delete, not an agent.
- **A project in one file:** `foreman export` writes all that foreman has of a project into a zip, and `foreman import` takes it in on another computer. It may hold a key, so keep it out of git.
- **Text fields can be edited:** clicks, moves by words, and Ctrl-Z. `r` replies on a question you put down for the agent.

If a script of yours calls `foreman run` and an agent runs that script, it takes the 75 for a failure after 4 minutes. Put `foreman run` around the script, or set `watch_seconds = 0`.

On Windows a job takes about 0.7 seconds longer to start than in 0.5.0. That is to be mended.

After the update, type `/reload-plugins` in every open chat, and open the views anew. Chats that still run 0.4.0 or later can go on using the record.

**New in 0.5.0**

- **One view for all.** foreman's view has tabs for the ledger and the reviews; `]` and `[` go between them, or a click. What you typed, selected and scrolled stays.
- **Installing foreman brings ledger-pane and adversarial-review.** An update brings them too. To do without one, type `/foreman ledger off` or `/foreman reviews off`. If you uninstall one, Claude Code does not load foreman.
- **Your own programs as tabs:** name them under `[[screens]]` in `~/.claude/foreman.toml`. A project cannot name one.
- **What work costs,** where Claude is billed by API use: today, this month, by project, session, agent and piece, in the view, on the session's page and with `foreman cost`. It is Claude Code's estimate, not the bill, and counts from this version on. With a budget under `[cost]` you and the session are told once it is reached; nothing is stopped.
- **Ask the agent something for later.** `n` puts down a question about the piece, ticket or row that is selected. Claude gets it when something lands or at a pause, and answers in the ledger. One that became a bead shows its row of the plan.
- **A file opens within its project,** which opens first if it is not open yet. An agent's worktree is a project of its own. Android Studio is known too, as `studio`. What an editor leaves in the folder is not counted as an agent's change.
- **All plans of a project in a list:** `l` on the plan's page, closed ones too. A session still keeps one open plan.
- **Short jobs go ahead of waiting ones** where they are over in time, cores are shared as memory is, and `foreman stop <number>` has a session take back a job of its own.
- The state page says which quick checks this code lacks, and which tickets are open.
- The keys named at the bottom of the view can be clicked.

After the update, type `/reload-plugins` in every open chat, and open the views anew. The record gets a new table for what work costs; chats that still run 0.4.0 or later can go on using it.

**New in 0.4.2**

Mended after a reviewer could build nothing:

- **A build that names no piece and is started in a folder without a piece's code** is refused with that folder's name, and with what to do: start foreman in the folder that has the code, a reviewer in the review's copy. That a script goes there by itself is not enough. If you tell your reviewers how to build in the settings of adversarial-review, the README has a clearer line for it.
- **A reviewer's build is named `review's build`** among the jobs of a piece and in the view, so that one that fails is not taken for the writer's.

After the update, type `/reload-plugins` in every open chat. Nothing in the record changes.

**New in 0.4.1**

Mended after the first real piece of work on 0.4.0:

- **A build or check for a piece is refused in a folder that does not have the piece's code,** before it takes its minutes, and foreman names the folder to start it in. Before, it ran, counted for the other code, and the piece only said "older by 13 files". `--anyway` runs it all the same.
- A result that is from another folder says so, `quick checks ran in …`, in place of "older".
- The message on a job that was handed over says only "go on yourself" where no agent was at work when that was done.
- The state page names the open tickets that no row of the plan has, up to five.
- `foreman run --help` says what comes of `--if-failed` when the job passes: one line that says so.

After the update, type `/reload-plugins` in every open chat. Nothing in the record changes.

**New in 0.4.0**

- **Open files from the view.** `o`, or a click on its name, opens a file that a piece, a row of the plan, a question, a bead or a log names, in your editor and at its line. A piece's own worktree comes first. You can set a program for each kind of file, for all projects or one, under `[open]`.
- **Read a bead** from its row of the plan: Enter shows its whole text.
- **Points for a pull request, and what is still owed.** The session keeps both when they come up. The points of a wave come in one call when it is to land. What is owed outlives its piece, and ends only when somebody says why. `foreman notes` prints them, and `--export` and `--import` take them to another computer.
- **Tickets of GitHub, Jira and other trackers count in the plan** as beads do, as the ledger has them. It takes ledger-pane 3.6.0.
- **Why something landed without a check:** the session is asked once, and its line stays with the piece. The landing goes on.
- **A test that breaks something only in a copy** can say so, with `--in-copy`. The folder is then not said to perhaps hold the fault.
- **More texts to paste** with which Claude helps you set things up: foreman, the ledger and the reviews together; notes you keep elsewhere; and the looks and editors of the views.
- **Esc goes back a step everywhere,** and from the ledger and the reviews back to foreman, with ledger-pane 3.6.0 and adversarial-review 0.21.0.

Mended after the reports of a real wave and of a plan that was moved in:

- **The message on a job that was handed over says who goes on:** the agent that is at work on the piece, a fresh one, or the session itself where it handed the job over. Before, it always asked for a fresh agent, also beside one that was at work.
- **A job on another computer says how its result comes to count:** its command prints `foreman-code:` and the whole ID of the commit that is there. Nothing is said any more of changes in this computer's folder, which do not matter to it.
- A job that prints nothing for five minutes or more says so in the view and on the state page, `no output for 16 min`.
- `foreman run` in a repository that lies within another project's folder names the project where it looked, and the one above that has the piece.
- A row of the plan that was dropped when you approved it, and was taken up later, is marked "taken up again since you approved". Tickets that a finished row still has open in the tracker are named.
- The state page says how a session takes off what is done of the things that are due.

After the update, type `/reload-plugins` in every open chat. Chats that have 0.2.1 or later keep foreman's tools until then. To them, what is owed is a thing that is due, which they can end without saying why.

**New in 0.3.0**

- **A plan for work of many waves,** kept in foreman in place of a table by hand. Rows have an order, groups, what they come after, what they are not worked on beside, and decisions of yours that they wait for. `g` opens it in the view.
- **It updates by itself when work reaches the main branch:** the session gets one message with what landed, what is done and what can begin. A merge into a wave's branch does not count, and what is not known is never taken for done.
- **A plan that is half done can move in:** what was finished before is entered with its day and pull request.
- **Beads are optional in it.** Name a bead or an epic in a row, and foreman counts what is closed, and says which open ones no row has. With a plan, the ledger's box on the board leaves beads out.
- `foreman plan --markdown` prints it as a table for a document, and `foreman plan --export` all of it, to be made again from that file.
- The worktrees of agents that lie in the project's folder no longer count as files that are not committed.

After the update, type `/reload-plugins` in every open chat. Chats that have 0.2.1 keep foreman's tools until then; those with an older version lose them.

**New in 0.2.1**

Mended after an independent review of handing jobs over, and three reports from a real wave:

- **The message on a job that was handed over always comes,** also when the last open work landed or was given up meanwhile, and is told again until the session has it.
- **It says what the result is worth:** when files changed while the job ran, when it ran on other code than it was handed over with, or when the other computer did not say on which.
- A runner that comes too late does nothing, one that waits lives through a record that is busy, and one that is gone no longer holds up the message for 15 minutes.
- With `--if-failed`, a `break` job asks for an agent when nothing failed, and a measurement never does by its exit code.
- **A folder is said to perhaps hold a fault** until it is committed or every full check passes on the same files. The rule of 0.2.0 could hide one that was there.
- Short bursts of memory are measured again: only a job that did nothing for 30 seconds is looked at less often.
- A wave's own quick checks are shown, and do for the pieces that are in it. A failure says when files changed since. A command that could not be started is no longer called a failed check.
- Later updates need not take foreman's tools from chats that are not loaded again yet.

After the update, type `/reload-plugins` in every open chat. The record is the same as in 0.2.0.

**New in 0.2.0**

- **No agent has to wait for a long job.** One that waits for more than five minutes has all it knows loaded again when it goes on: in a real wave that was about a fifth of what the agents cost. With `foreman run --then notes.md -- <command>` foreman takes the job, and the agent ends. Once all jobs handed over for a piece are done, the coordinating session gets one message with the results, the logs and the notes, and starts a fresh agent if one is needed. With `--if-failed` it is asked to only if something failed. Without notes nothing is handed over. The job keeps its place in line and its limits, and goes on if Claude Code is closed.
- The state page says what a waiting agent costs to wake, `waiting, cold: 220k to load again`, and the page of a piece how often that happened and how many tokens it was.
- A job that took longer than five minutes says that it could be handed over. The worker types are told to do so.
- The message on your subscription's limits no longer has the session write to agents that wait.
- A job of several commands says how many are done, `38 of 62`. `--as measure` is for measurements, which count for no step and cannot fail. A build that is over at once says that there was perhaps nothing to build.
- foreman takes a quarter of the processor time beside a job that holds little memory and does not grow.

After the update, type `/reload-plugins` in every open chat and open foreman's views anew: older versions cannot read the record any more.

**New in 0.1.10**

- **Files that the quick checks do not cover:** name them with `ignore` under `[quick]` in your own settings, such as `ignore = ["specs/"]`. If only such files changed since a result, it still holds, and the page says why. A project's tracked file cannot set it, since it asks for less care.
- **Agents stay known when plugins are reloaded.** For up to half a minute after `/reload-plugins`, foreman took all agents for ended, and a second one might have been started on the same work.
- A wave is not called committed while some of its pieces are not all in it, a review with open findings not "passed" but "done", and the message on your subscription names the agents that have files not committed.

**New in 0.1.9**

Mended after a second report from a real wave:

- An agent that handed its work in is no longer called "ended, unfinished": while its files are not committed it says "handed in, not committed", and nothing once they are.
- A review that left out only what the settings ignore, such as the tracker's files, counts as one of the whole change.
- A reviewer is shown with the piece that it reviews.
- The message that an agent fills up goes by what changed since that agent began, and not by what was there before.
- The state page says when it is from; gives a piece's whole name, its running jobs and the computer that a job was on; calls a woken agent woken; says of a run that breaks something whether anything failed; and is clearer in several other words.
- A waiting job says for how long it waits, and for what: memory, cores, or a job that runs alone.

**New in 0.1.8**

- **How much of your subscription is used:** the 5-hour and the weekly limit, with when each resets, in the view and on the state page. A session that coordinates work is told once when one is nearly used up, so that it starts nothing large just before all stops. `tell_at_percent` under `[subscription]` says when; 85 is usual. They are your account's, and as new as the last answer any session got.
- The top of the board names the topic that it shows, after the project: `wovenspec › code-spec-changes`.

**New in 0.1.7**

- **The ledger of the work at hand.** The board, its counts and the state page show the questions and tickets of the topic that the coordinating session is in, and what a piece waits for. Until now they showed those of the whole project, where the questions of a chat long gone were easily taken for current ones. One line names what is left out, by topic, and `T` shows all.
- With ledger-pane 3.5.0 this holds for beads and tickets too, and the ledger opens in that topic. An older one tells only of questions.

**New in 0.1.6**

- **Reviewers can build through foreman.** It refused every build in a copy that adversarial-review makes, since such a copy is in no repository. Now it goes by the review that the copy is of, and `--piece` and `--wave` work there too.
- A job's result says that the cores are those it used on average, and a job that breaks something is no longer called "passed" where its command ended with exit code 0: whether the fault was caught, only its log says.
- After a compaction that the session asked for, the state page comes first. If other news waited, it comes in the same message, where the page could come a turn late.

**New in 0.1.5**

- **Jobs share cores as well as memory.** A job says with `--cores` how many it takes, and waits until they are free. Without that, foreman goes by what the same command used the last time. It holds jobs back, and does not stop one from using more than it said. `cores` under `[machine]` leaves some for you.

After the update, type `/reload-plugins` in every open chat and open foreman's views anew: older versions cannot read the record any more.

Mended after a first user's report and the first hour of a real wave (0.1.3 and 0.1.4 were not released):

- Answers that you gave no longer fill the state page. They are there in full where they are needed: on the page after a compaction or a handover, where they stand for good, and where an open piece waits for one. Else only the questions are named.
- The message that an agent's context fills up says what its piece has by now, and advises by that: a fresh agent is of use only where something is done already.
- A piece that is to wait for a question is answered with that question's title, and a number that the ledger does not have is refused.
- The size of the session's context, and of its agents', goes by the window you set for compaction, and not by the model's. With 800k of 1M, what was called 70% was 88%.
- What foreman has to tell comes with the next prompt, whoever sends it, and no longer a whole turn late in one of its own.
- With its first piece, or `/foreman on`, a session's agents that are already at work are followed too, also after `/reload-plugins`. Before that the state page says that they are not followed, in place of "no agents at work".
- A session that asked to be compacted gets the state page also without a piece.
- `foreman run` without `--piece` and `--wave` finds the piece by the code in the folder. So reviewers' builds count for the right one.
- Questions of other sessions are named by topic, and `foreman run --help` works.
- The worker types were seen in sessions that coordinate nothing, and are hidden there now.

**New in 0.1.2**

- **Agents that compact at a size of your choice:** a session that coordinates work can start `foreman:worker-120k` and `foreman:worker-250k`, or the sizes you set with `workers` under `[agents]`.
- **An agent's own limit counts.** The page and the view say at which size an agent compacts, and how full it is and the message at 70% go by that. Until now they went by its model's whole window, so an agent with a limit of its own never seemed full. `autoCompactWindow` in your agent files is read too.
- **What an agent's summary keeps when it compacts:** its task word for word, its piece, the files it changed, what did not work and what is left. The session can add words of its own for one agent, with the tool `compact`.
- How often an agent was compacted is written the same way for any number, such as `compacted 3×`.
- Once you have it, run `/reload-plugins` in each open chat, and close and reopen each open view, since the record gets new columns again.

**New in 0.1.1**

- How full each agent's context is, against its own model's window, and how often it was compacted: in the view, and on the session's page. The session gets one message when an agent passes 70% (`full_percent` under `[agents]`), and what each had at its end is kept.
- What is open in the ledger is a box on the board now, with a tab each for all, decisions, beads and tickets, and how many there are. `l` goes to the next tab, and Enter opens the item in the ledger. It takes ledger-pane 3.4.0 or later.
- Once you have it, run `/reload-plugins` in each open chat, and close and reopen each open view: the record gets new columns, and 0.1.0 can't read it after that. Nothing in it is lost.

**New in 0.1.0**

- A terminal view of all work: in development, committed and landed, what waits on you, and the jobs that run. Colors by tag, and a background of any color.
- A page that tells the coordinating session the same, worked out from git, your reviews and your ledger. It gets it again after every compaction, and can compact itself at a moment of its choice.
- `foreman run`: one line for the builds and tests of all projects, with limits. A job that grows without end is stopped with all it started.
- Results that belong to exact code, and show as older once files change.
- You acknowledge finished work, bring it back, or flag it with a line to the session. Nothing is deleted.
- Work goes from a lost session to a new one with `/foreman take`.

## Use it in Claude Code

You need nothing from this page. With Claude Code @NEEDS@ or later, run this in a terminal, and then `/reload-plugins` in Claude Code:

```
claude plugin install foreman --marketplace richATavail/ai-plugins-skills
```

If you have it already:

```
claude plugin marketplace update richatavail
claude plugin update foreman@richatavail
```

On a computer that had it before December 30, 2026 the marketplace has its former name: write `plugins-skills` for `richatavail` there.

Then run `/reload-plugins` in each chat that is open.

`/foreman-terminal` puts the program in place and shows how to open the view in any terminal. [More about the plugin](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/foreman/README.md)

## The program by itself

The plugin has it for every system already. These are for a computer where you only want to look at a record, or run its command line.

| Computer | Download |
|---|---|
| Mac with Apple silicon (M1 or later) | `foreman-@VERSION@-macos-arm64.tar.gz` |
| Mac with an Intel processor | `foreman-@VERSION@-macos-x86_64.tar.gz` |
| Windows, Intel or AMD | `foreman-@VERSION@-windows-x86_64.zip` |
| Windows, ARM | `foreman-@VERSION@-windows-arm64.zip` |
| Linux, Intel or AMD | `foreman-@VERSION@-linux-x86_64.tar.gz` |
| Linux, ARM | `foreman-@VERSION@-linux-arm64.tar.gz` |

**Mac or Linux.** Change the name in the first line to the one for your computer:

```sh
NAME=foreman-@VERSION@-macos-arm64
curl -LO https://github.com/richATavail/ai-plugins-skills/releases/download/foreman-@VERSION@/$NAME.tar.gz
tar -xzf $NAME.tar.gz
./$NAME/foreman view
```

**Windows**, in PowerShell:

```powershell
$name = "foreman-@VERSION@-windows-x86_64"
Invoke-WebRequest "https://github.com/richATavail/ai-plugins-skills/releases/download/foreman-@VERSION@/$name.zip" -OutFile "$name.zip"
Expand-Archive "$name.zip" .
& ".\$name\foreman.exe" view
```

Move the program to a folder on your `PATH` to run it as `foreman view`. `?` in the view lists its keys.

The programs are not signed. Downloaded with a browser instead, macOS or Windows may refuse to start one, or ask first. `SHA256SUMS.txt` has the checksum of each download.

## Which file is which

`foreman.zip` is the Claude Code plugin with the program for all six kinds of computer. Claude Code downloads it by itself; you don't need it.

It is made on macOS. On Windows 11 its jobs were tried by hand, but not yet its view or a Claude session with it. On Linux jobs were tried from another computer, and all else only by its automated tests.
