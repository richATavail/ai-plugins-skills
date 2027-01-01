ledger-pane keeps the decisions and tickets waiting on you when you work with AI agents: in a pane inside Claude Code, or in any terminal.

**New in 3.15.3**

- **An answer that Claude filled in itself is no longer recorded as yours.** Claude can send an answer, or a note, along with a question it puts to you. If you have set up a `PreToolUse` hook that allows the question and hands it back as it came, you were not asked, and the ledger took Claude's answer for your decision or for your choice of a topic. Now it is left out, and the decision stays open; decisions recorded earlier are not changed.
- **What you write in a question dialog in place of picking is kept.** Some apps give it to Claude apart from the answers, and the ledger left it out. Now it stands with the question, which stays open until Claude settles it. Only if the dialog also asked for the session's topic, and you left that unanswered, are your words not recorded, since they may be about the topic.
- **A note that you type beside an answer is kept** with that answer.
- **A question that Claude sent in a wrong form is no longer recorded** as an open decision. Claude Code refuses it before you see it, and Claude asks again.

To know: the notification that a decision waits, which Claude sends since 3.15.2, has now been seen to arrive on a phone, with Remote Control.

After the update, type `/reload-plugins` in every open chat.

**New in 3.15.2**

- **Claude now sends the notification that a decision waits,** since those that the plugin sent did not reach the phone. Claude is asked to as it records the decision. If it did not, it is woken for it a minute later, once, if the decision still waits, you wrote nothing in the chat and you are not at the terminal. This costs a little usage, and a turn where Claude has to be woken. One may still come just after you answered. As before, you need Remote Control and "Push when Claude decides" in Claude Code's `/config`, and `/ledger notifications off` turns them off. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/ledger-pane/README.md#being-told-on-your-phone).
- **`/ledger notifications` says of each** whether Claude was asked, sent it or was woken for it, what Claude Code answered, and whether it was let go.
- **Your questions no longer go to a worker in the background.** A session started with `claude --bg`, such as foreman's workers, could be given a question you had put down, and the chat you use heard nothing of it. Now it gets none, and can answer none, until you have come to it: typed something there, written to it from your phone or from Slack, opened it in an app, or answered a question that Claude put to you there. A thread that a worker already has goes to the chat you use, with all that was said on it. Your answers to decisions still go to the session that asked. Beside foreman 0.14.1 or older, a worker that coordinates others may still be handed a question when something has landed; it cannot answer it, and your chat gets it too. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/ledger-pane/README.md#asking-claude-something-for-later).
- **The task of a worker in the background is no longer taken for your answer.** Nor is what a script or an agent starts `claude -p` with. One that began like `D-7KQ2: 1` was recorded as your answer to that decision. Now nothing a session in the background is told counts as yours until you have come to it, and again after it was stopped and started anew, as foreman does to tell a worker more.
- **Claude waits a few seconds at most for the ledger to be read again** after it changed or settled a decision. Before, a read that got stuck held it up.

After the update, type `/reload-plugins` in every open chat, and open the view anew. A background session that still runs an older version goes on taking questions until it has ended or loaded the plugin again.

**New in 3.15.1**

- **In some chats the notifications of 3.15.0 never reached the phone.** They now have a timer of their own, so that nothing else the plugin does can hold them up. That was not enough: they may still not reach your phone, though Claude Code says that they were sent. 3.15.2 mends that. `/ledger decisions` shows on the phone what waits.
- **`/ledger notifications` says step by step what became of the chat's last ones,** up to what Claude Code answered. If one does not reach you, look there.

After the update, type `/reload-plugins` in every open chat.

**New in 3.15.0**

- **Your open decisions in the chat, also on your phone:** `/ledger decisions` prints those of the chat's topic, each with its options by number and a line to copy. Send that line, such as `D-7KQ2: 1`, and it is your answer: the ledger records it, and Claude is told which option the number is. `/ledger decisions all` prints those of the whole project. Claude reads nothing of what is printed, so it costs no usage. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/ledger-pane/README.md#on-your-phone).
- **Your phone tells you when a decision waits,** if you are away and wrote nothing in the chat for a minute. Several become one notification, with at most one in ten minutes from each chat, and Claude is never held up by it. It needs Remote Control and "Push when Claude decides" in Claude Code's `/config`. `/ledger notifications off` turns them off in all your projects. [More](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/ledger-pane/README.md#being-told-on-your-phone).

After the update, type `/reload-plugins` in every open chat.

**New in 3.14.0**

- **A session in the background is no longer asked for its topic.** Nobody was there to answer, and it waited. Its questions stand in no topic, or, where foreman 0.13.0 started it, in that of the chat it works for.

After the update, type `/reload-plugins` in every open chat.

**New in 3.13.0**

- **Links in the text:** write `[the design](docs/links.md:40)`, or `[the page](https://example.com)`, in a question, an answer or a decision, and only "the design" shows, as a link. A click opens the file at its line in your editor, or the page in your browser. A box beneath the link says where it leads, and `⧉` in it copies that. While you edit a message, you see it as you wrote it.
- This works in the pane inside Claude Code and in the terminal view.

After the update, type `/reload-plugins` in every open chat, and open the view anew.

**New in 3.12.0**

- **Copy a thread:** `Y` on a question in the terminal view copies all of it, and a click on `copy` beside a message copies that one alone.
- **Text you mark with the mouse** no longer has the line at its left in it.

After the update, open the view anew.

**New in 3.11.0**

- **A question for one chat:** pick a chat in foreman's view (`T`, foreman 0.9.0) and press `n`, and the question goes to that chat, whatever topic it is in. If the chat is closed, the question waits until it is open again, or `g` on it has it go by its topic.
- **What you put down for Claude arrives sooner:** along with the next message its chat gets, or once that has been idle for two minutes, also while its agents work.
- **`>` and `<` move between the tabs** of the terminal view. `l` and `L` still do, too.

**Type `/reload-plugins` in every open chat before you write to one of them.** A chat that still runs an older version can go on using the ledger, but does not know that a question is for another chat, and may take it.

The ledger gets a new column.

**New in 3.10.0**

- **Edit your last message on a question** in the terminal view, with `e`, until an agent has it. While you do, it is held back.
- **Copy text with the mouse:** drag over it, and it is copied when you let go, over SSH too where your terminal allows it. In a text field Shift with an arrow marks, Ctrl-C copies and Ctrl-X cuts. Only what is in view can be marked; `y` copies the whole of what is selected.
- `background` in the view's settings takes any color. foreman 0.8.0 lets you pick all colors from a list.
- **After an update a chat says what to do.** Where it can no longer start its program, since the update took the old version's folder away, it names `/reload-plugins`. Before, it gave the system's bare error.
- Several chats that start together after an update no longer delete each other's copy of the program.

After the update, type `/reload-plugins` in every open chat, and open the view anew. The ledger gets a new form; versions that could use it before still can.

**New in 3.9.0**

- **Threads.** The questions you put down for the agent, with all that was said on each, are now called that: on the tab in the terminal view, and behind `l` in the pane. The keys are the same.
- **A reply costs less.** The chat that still has a thread gets only what is new on it. After a compaction, or in another chat, Claude gets the whole.
- **`ledger-pane settings`** prints what is set, which file it comes from, and what does not count. foreman 0.7.0 shows and changes it on a page.
- `?` in the terminal view says which version runs.

After the update, type `/reload-plugins` in every open chat, and open the view anew. The ledger is the same as in 3.8.1.

The marketplace is now named `richatavail`; it was `plugins-skills`. If you have it already, nothing changes for you and updates go on under the old name. [How to change it](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/README.md#its-former-name) without losing your options.

**New in 3.8.1**

Mended after an independent review, in the text fields of the terminal view:

- **Ctrl-Z takes back only what you typed last,** also after Ctrl-A, Ctrl-E, Alt-B or Alt-F. Before, it took what was typed before that as well.
- A pasted line that begins with an invisible character and many spaces no longer ends the view.

After the update, type `/reload-plugins` in every open chat, and open the view anew.

**New in 3.8.0**

- **Reply to an answer, as in a thread.** `r`, or a click on `r reply` beneath the answer, writes back on a question that you put down for the agent. It waits again, all that was said stays together, and a long thread opens at its newest message in the terminal view. Before, the key was `a`.
- **Text fields can be edited** in the terminal view: a click puts the cursor somewhere else, Option, Alt or Ctrl with an arrow goes a word, the same with Backspace deletes one, and Ctrl-Z takes back a change. The README lists the keys.
- The headings of a thread all have one color.

After the update, type `/reload-plugins` in every open chat, and open the view anew. The ledger is the same as in 3.7.0.

**New in 3.7.0**

- **Ask the agent something for later.** Put down a question that is not urgent, in the pane with `l` and `n`, or in the terminal view on the tab **For the agent**. Claude gets it at a pause in its work, answers in the ledger, and it stays there until you close it. One that begins with `!` goes to it at once, and `p` makes a bead of one. `ledger-pane view --tab questions` opens the list.
- **A file opens within its project,** which opens first if it is not open yet. An agent's worktree is a project of its own. Android Studio is known too, as `studio`.
- **`/ledger off`** turns the ledger off altogether, and `/ledger on` on again, for whoever uses foreman without it. Nothing recorded is deleted.
- The keys named at the bottom of the terminal view can be clicked, and line breaks in what you type are shown.
- The terminal view ends when its window is closed, also where nobody tells it.
- foreman 0.5.0 shows this view in a tab of its own.

After the update, type `/reload-plugins` in every open chat. The ledger's file takes a new form that versions from 3.0.0 on can still use, but they do not show the questions.

**New in 3.6.0**

- **Open files from the terminal view.** `o`, or a click on its name in the details, opens a file that a question or a ticket names, in your editor and at its line. You can set a program for each kind of file, under `[open]` in `view.toml`, or once for this and foreman.
- **Esc goes back a step,** out of the details and then up, and at last back to foreman where that opened the view. `u` goes up at once, as before.
- `ledger-pane read --ticket <name>` tells of single tickets, open or not, by which foreman 0.4.0 counts those of GitHub, Jira and others in its plan.
- **The README has a text to paste** with which Claude helps you connect your trackers and set up the view.

After the update, type `/reload-plugins` in every open chat. The ledger is the same as in 3.5.0.

**New in 3.5.0**

- **An answer to a chat that is closed is no longer lost sight of.** An answer goes to the chat that asked, and waited there unseen when that was closed. The terminal view now says so at the question and when you answer, and `g` gives the question, or all of that chat's, to a chat that is open in the same project, with the answers that wait. Nothing moves by itself.
- `ledger-pane view --topic <name>` shows one topic. `ledger-pane read` tells in which topic each Claude chat and each ticket is, by which foreman 0.1.7 shows only what is of the work at hand.

After the update, type `/reload-plugins` in every open chat: one with an older version does not say that it is open, and the view takes it for closed.

**New in 3.4.0**

- **Tabs in the terminal view:** All, Decisions, Beads and Tickets, each with how many are open where you are. `l` and `L` go from one to the next, or click them. On a tab a project shows its items at once, without the topics that have none.
- `ledger-pane view --item <name>` opens the view at a ticket, as `--decision` does at a decision, and `--tab <name>` on a tab.
- `ledger-pane read` also gives the open tickets of a project, and how many decisions, beads and tickets are open.

**New in 3.3.0**

- Other programs can read the ledger: `ledger-pane read --project <folder>` prints a project's decisions as JSON, with who answered each one: you, Claude from the chat, or nobody. The new plugin foreman shows them beside the work they hold up.
- `ledger-pane view --decision <id>` opens the terminal view at one decision.
- A question dialog in Claude Code that closed by itself, unanswered, is now recorded as that, and no longer as your answer.

**New in 3.2.0**

- **Answer several questions in a batch.** Press `b`, in the terminal view or the pane, and what you answer is held: no agent acts on your first answer while you are still at the third. `b` again sends it all, and the last question answered sends it by itself. `w` takes an answer back.
- Several answers to one Claude Code chat now go in one message, no longer one after the other. If Claude leaves one of them open without a word about it, it is reminded once.
- Fixed: an answer given in the pane after you had stopped Claude with Esc was lost. It goes at once now. One given in the terminal view waits until you answer something in the pane, or until Claude's next turn has ended.
- Once you have it, run `/reload-plugins` in each open chat, and close and reopen each open terminal view. Your ledger stays as it is, with a copy made first; 3.1 goes on working beside it, but shows nothing of what is held.

**New in 3.1.4**

- Fixed: an answer given in the terminal view did not reach a waiting Claude Code chat once a subagent had started to work in the background, until the chat's next turn had ended.

**New in 3.1.3**

- Fixed: the plugin recorded nothing, and said that its program was not there, once the folder a chat was in had been deleted, such as a removed worktree.

**New in 3.1.2**

- Fixed: the line at the top of the terminal view counted the whole project inside a topic or a session. It now counts what is open where you are, and says it in words, as the pane does: `12 open decisions · 90 tickets`.

**New in 3.1.1**

- Fixed in the terminal view, on a Mac and Linux: a key pressed just as the window changed its size did nothing until you pressed another.
- Fixed on Windows: the terminal view takes a `view.toml` that PowerShell wrote, as with `ledger-pane view --looks > view.toml`.
- An [example of the view's looks](https://github.com/richATavail/ai-plugins-skills/blob/main/ledger-pane/view.example.toml), with every setting explained.

## Use it in Claude Code

You need nothing from this page. With Claude Code @NEEDS@ or later, run this in a terminal, and then `/reload-plugins` in Claude Code:

```
claude plugin install ledger-pane --marketplace richATavail/ai-plugins-skills
```

If you have it already:

```
claude plugin marketplace update plugins-skills
claude plugin update ledger-pane@plugins-skills
```

Then run `/reload-plugins` in each chat that is open.

`/ledger` opens the pane, and `/ledger-terminal` shows how to open the ledger in any terminal. [More about the plugin](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/ledger-pane/README.md)

## Use it without Claude Code

Download the one for your computer. It is a single program, with nothing else to install. It shows an empty ledger until [an agent is connected to it](https://github.com/richATavail/ai-plugins-skills/blob/main/ledger-pane/README.md#give-it-to-an-agent) and records something.

| Computer | Download |
|---|---|
| Mac with Apple silicon (M1 or later) | `ledger-pane-@VERSION@-macos-arm64.tar.gz` |
| Mac with an Intel processor | `ledger-pane-@VERSION@-macos-x86_64.tar.gz` |
| Windows, Intel or AMD | `ledger-pane-@VERSION@-windows-x86_64.zip` |
| Windows, ARM | `ledger-pane-@VERSION@-windows-arm64.zip` |
| Linux, Intel or AMD | `ledger-pane-@VERSION@-linux-x86_64.tar.gz` |
| Linux, ARM | `ledger-pane-@VERSION@-linux-arm64.tar.gz` |

**Mac or Linux.** Change the name in the first line to the one for your computer:

```sh
NAME=ledger-pane-@VERSION@-macos-arm64
curl -LO https://github.com/richATavail/ai-plugins-skills/releases/download/ledger-pane-@VERSION@/$NAME.tar.gz
tar -xzf $NAME.tar.gz
./$NAME/ledger-pane view
```

**Windows**, in PowerShell:

```powershell
$name = "ledger-pane-@VERSION@-windows-x86_64"
Invoke-WebRequest "https://github.com/richATavail/ai-plugins-skills/releases/download/ledger-pane-@VERSION@/$name.zip" -OutFile "$name.zip"
Expand-Archive "$name.zip" .
& ".\$name\ledger-pane.exe" view
```

Move the program to a folder on your `PATH` to run it as `ledger-pane view`. `?` in the view lists its keys. [More about the program, and how to give it to an agent such as Zed's](https://github.com/richATavail/ai-plugins-skills/blob/main/ledger-pane/README.md)

The programs are not signed. Downloaded with a browser instead, macOS or Windows may refuse to start one, or ask first. `SHA256SUMS.txt` has the checksum of each download.

## Which file is which

`ledger-pane.zip` is the Claude Code plugin with the program for all six kinds of computer. Claude Code downloads it by itself; you don't need it.

It works on macOS and Windows 11. On Linux its tests pass, but it has not been tried by hand.
