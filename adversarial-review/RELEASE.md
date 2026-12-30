adversarial-review has an independent agent review a change, or existing code, in Claude Code, and keeps what it finds until each finding is dealt with.

**New in 0.25.1**

Nothing changes in how you use it. It is built anew with the part of the terminal view that it shares with foreman 0.11.0, so that both have the same.

**New in 0.25.0**

- **Copy text with the mouse:** drag over it, and it is copied when you let go, over SSH too where your terminal allows it. In a text field Shift with an arrow marks, Ctrl-C copies and Ctrl-X cuts. Only what is in view can be marked; `y` copies the whole of what is selected.
- `background` in the view's settings takes any color. foreman 0.8.0 lets you pick all colors from a list.
- **After an update a chat says what to do.** Where it can no longer start its program, since the update took the old version's folder away, it names `/reload-plugins`. Before, it gave the system's bare error.
- Several chats that start together after an update no longer delete each other's copy of the program.

After the update, type `/reload-plugins` in every open chat, and open the view anew.

**New in 0.24.0**

- **`adversarial-review settings`** prints what is set, which file it comes from, and what does not count. foreman 0.7.0 shows and changes it on a page.
- `?` in the terminal view says which version runs.
- The README begins with how to get your first review.

After the update, type `/reload-plugins` in every open chat, and open the view anew.

The marketplace is now named `richatavail`; it was `plugins-skills`. If you have it already, nothing changes for you and updates go on under the old name. [How to change it](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/README.md#its-former-name) without losing your options.

**New in 0.23.1**

Mended after an independent review, in the text fields of the terminal view:

- **Ctrl-Z takes back only what you typed last,** also after Ctrl-A, Ctrl-E, Alt-B or Alt-F. Before, it took what was typed before that as well.
- A pasted line that begins with an invisible character and many spaces no longer ends the view.

After the update, type `/reload-plugins` in every open chat, and open the view anew.

**New in 0.23.0**

- **Text fields can be edited** in the terminal view: a click puts the cursor somewhere else, Option, Alt or Ctrl with an arrow goes a word, the same with Backspace deletes one, and Ctrl-Z takes back a change.

After the update, type `/reload-plugins` in every open chat, and open the view anew.

**New in 0.22.0**

- **A file opens within its project,** which opens first if it is not open yet. Android Studio is known too, as `studio`.
- **Short answers.** Settling a finding, closing or reopening a review no longer gives Claude the review's whole goal back, and a list has only its first line. Looking up one review still gives it whole.
- **`/review-pane off`** turns the reviews off altogether, and `/review-pane on` on again, for whoever uses foreman without them. No review is deleted.
- A review whose reviewer is gone no longer counts as at work.
- The keys named at the bottom of the terminal view can be clicked, and line breaks in what you type are shown.
- The terminal view ends when its window is closed, also where nobody tells it.
- foreman 0.5.0 shows this view in a tab of its own.

After the update, type `/reload-plugins` in every open chat.

**New in 0.21.0**

- **Esc goes back a step in the terminal view,** and back to foreman where that opened it, as in foreman's and the ledger's views.
- **The README has a text to paste** with which Claude helps you write a checklist for what goes wrong in your project.

**New in 0.20.0**

- Other programs can read a project's reviews: `adversarial-review read --project <folder>` prints them as JSON, those of its other worktrees too, with the exact state each one looked at. The new plugin foreman shows them beside each piece of work.

**New in 0.19.0**

- Two reviewers with a goal each: `--second-goal "<text>"` has a second reviewer judge the same state by another goal, as for a large change. The comparison shows what each was asked.
- Any two finished reviews of one state can be compared, and not only two that were started together.
- While a reviewer is at work, nothing in its review's folder names the other one.
- Ask about places: `--look-at "<place or question>"` reaches a reviewer only once it has concluded by itself. It may then conclude again, and the report has both conclusions and what was found by asking.
- Serious defects that were there before the change are listed apart. They count neither for the numbers nor for the conclusion, and are settled like the others before the review is closed.
- What was not checked has IDs, such as `N1`. You can record what became of each, and closing a review names those nobody followed up.
- A reviewer can correct its own finding, and the report keeps what it said before. Its last line has the counts from the tool, and none of its own.
- Your personal project settings, `.claude/adversarial-review.local.toml`, count in every linked worktree now, below the worktree's own. Until now they were missing there without a word.
- Ask Claude for the review settings to learn which file set what.
- A start says whether the folder of the reviewers' copies was found in Claude Code's settings files, and points out an `additionalDirectories` that stands where it does nothing.

**New in 0.18.0**

- Reviews no longer fill your disk: when one ends, build output (whatever git ignores) is removed from the reviewer's copy. Your own files and the reviewer's trials stay. The next review of an exact state clears what older reviews left, too.
- Each review says how much it holds on disk, however many files that is, and what was removed. A session that lists the reviews sees it for each.
- A second look at a mend alone: give `--base` with `--since`, as after a merge. The earlier findings are checked off all the same, and you are told how much came in between and is not looked at.
- Without `--base` a second look names the merges in the change, how much they brought, and which base leaves them out.
- After two blind reviews a second look checks off the findings of both.
- Say how reviewers build in a project: `[[building]]` in your settings holds lines for every brief, such as the number of jobs or a compiler cache.
- `--no-build` has a reviewer build and run nothing, for when your computer is needed for something else.
- A program in your settings can wait until a review asks for it, with `use = "asked"`.
- A reviewer with a copy to build in may be silent for 45 minutes before it counts as gone, and not only where a program was named.
- An idle chat no longer shows as at work in the terminal view because an agent in the background is.

**New in 0.17.0**

- Two reviewers, blind to each other: `--second <profile>` has another model or effort review the same exact state. The comparison says what both found, what only one did, what became of each, and what each review cost.
- It also says whether one reviewer came across the other's review.
- A second look: `--since <run>` reviews what changed since an earlier review of an exact state. A fresh reviewer checks off what was found there, without being told what became of it.
- A session may pass on the writer's own checks, once you allow it. The reviewer sees which commands were run and what failed, and never that one passed.
- A reviewer of an exact state can run the program: `--build` names the command, or your settings do for a project. It is built in the reviewer's own copy, so it is of the state under review.
- The brief tells it to read `--help` first, to keep every trial in the review's folder, and what a debug build does not show.
- What reviewers leave of their trials is counted, and shown in the report and the terminal view.

**New in 0.14.0**

- Each review says what it cost, at Anthropic's list prices, and how long it took: in the report, the pane and the terminal view. Reviews from before say nothing of it.
- `$` in the terminal view sets the cost of all reviews beside what they found, real and false, by model and by profile.
- Prices are settings with a day, and you can add your own. Tokens are kept, never a price, so one that is mended counts for old reviews too.

**New in 0.13.0**

- Keep the reviews of all worktrees of a repository together, in its main checkout, where they outlive a worktree: `place = "main"` under `[runs]` in `~/.claude/adversarial-review.toml`. Without it nothing moves.
- The pane and the terminal view then show the reviews of every worktree, each with its branch, and any worktree will do to settle or close one.
- Several reviews can be at work at once in the pane: it says how many, adds them up in the status line, tells you when each ends, and lets you start another meanwhile.
- A review that starts no longer takes the pane from one that is still at work.

**New in 0.12.0**

- Review an exact state while work on it goes on: what is staged (`--staged`), a commit (`--commit`), a tree (`--tree`) or a patch (`--patch`), against `--base` or what is usual. The reviewer reads a copy, and your files, index and branches are left alone.
- A Claude session can do the same for another worktree, and for each patch of a stack.
- The report says if the worktree has moved on since, and in which files.
- Allow the copies once: add `~/.cache/adversarial-review` to `permissions.additionalDirectories` in your `~/.claude/settings.json`. Otherwise Claude Code asks, or refuses, before the reviewer reads them.

**New in 0.11.0**

- A review asks for the reviewer's effort after its model, by Claude's own names from `low` to `max`, and the report says both. Until now a reviewer ran at whatever effort its chat did.
- **The default reviewer is now Opus at high effort**, where it was Fable. Name another in `~/.claude/adversarial-review.toml`, under `[defaults]`: `reviewer_model` and `reviewer_effort`. If you named only a model there, it now runs at high.
- A Claude session can start a review by itself, once you allow it in your settings. The plugin's README says how, and what it may spend.
- Profiles: `--profile <name>` for choices you make together often. One is included, `plan`, which reviews a plan or a design by a checklist of its own.
- A wrong or misspelled setting is told with its file and name.

**New in 0.10.0**

- Each review ends with a conclusion: ready, ready after the findings it names, or not yet, and why.
- Each review says what its reviewer did not check: what it left out, could not run, or took on trust.
- When you settle a finding, the command that showed it can be kept with it, and your own severity beside the reviewer's.
- Fixed: a deep review of a change now names, in its report, a dimension whose reviewer did not finish and a finding that no verifier checked. Until now only the chat said so.

**New in 0.9.3**

- Fixed: Claude's review tools and the pane failed once the folder a chat was in had been deleted, such as a removed worktree.

**New in 0.9.2**

- Fixed: the pane shows the reviews of the project a chat was moved to. Claude desktop can start a chat in another folder first, and the pane went on looking there.
- Fixed: once you delete a project's only review in the pane, it is no longer shown.

**New in 0.9.1**

- Fixed: closing a terminal with the view of reviews open made the program crash, and a review that still waited for its chat could begin after that.

**New in 0.9.0**

- See and settle reviews in any terminal, such as one in Zed: `/review-terminal` in Claude Code shows how. Read a finding beside its code, press `1` when it is fixed, `2` when it is no defect or `3` for later, and close the review.
- Start a review from there: pick a branch, what is not committed, or files and folders, and hand it to a Claude chat that is open in the project, in Zed or in Claude Code.
- `/adversarial-review` takes `--branch [<base>]` and `--uncommitted`, so that it need not ask what to review.
- Fixed: a folder that git ignores is reviewed whole when you pick it by itself, also when git tracks a file in it.

Reviews you made with an earlier version are read as before.

## Install or update

You need nothing from this page. With Claude Code @NEEDS@ or later, run this in a terminal, and then `/reload-plugins` in Claude Code:

```
claude plugin install adversarial-review --marketplace richATavail/ai-plugins-skills
```

If you have it already:

```
claude plugin marketplace update plugins-skills
claude plugin update adversarial-review@plugins-skills
```

Then run `/reload-plugins` in each chat that is open.

`/adversarial-review` starts a review, `/review-pane` opens the pane, and `/review-terminal` shows how to see your reviews in any terminal. [More about the plugin](https://github.com/richATavail/ai-plugins-skills/blob/main/plugins/claude-code/adversarial-review/README.md)

## The program by itself

`/review-terminal` gives you the terminal view without a download. To have it on a computer without the plugin, to read reviews that were made elsewhere, take the one for that computer:

| Computer | Download |
|---|---|
| Mac with Apple silicon (M1 or later) | `adversarial-review-@VERSION@-macos-arm64.tar.gz` |
| Mac with an Intel processor | `adversarial-review-@VERSION@-macos-x86_64.tar.gz` |
| Windows, Intel or AMD | `adversarial-review-@VERSION@-windows-x86_64.zip` |
| Windows, ARM | `adversarial-review-@VERSION@-windows-arm64.zip` |
| Linux, Intel or AMD | `adversarial-review-@VERSION@-linux-x86_64.tar.gz` |
| Linux, ARM | `adversarial-review-@VERSION@-linux-arm64.tar.gz` |

Unpack it and run `adversarial-review view` in a project. The programs are not signed: downloaded with a browser, macOS or Windows may refuse to start one, or ask first.

## Which file is which

`adversarial-review.zip` is the plugin, with its program for all six kinds of computer. Claude Code downloads it by itself; you don't need it. `SHA256SUMS.txt` has the checksum of every download.
