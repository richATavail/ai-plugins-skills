# adversarial-review

An independent review of a change, or of existing code, in Claude Code, and the
tools to act on it:

- [`/adversarial-review`](skills/adversarial-review/README.md) launches one
  reviewer agent that has not seen your reasoning. It reads the diff, the code
  around it and the governing documents, tries to show where they disagree,
  and writes findings plus an HTML report to
  [`.adversarial-review/`](#where-reviews-are-kept) in the repository. With
  `--path` it reviews files and folders as they stand, with no change needed, in
  or out of a git repository.
- [`/adversarial-review-resolve`](skills/adversarial-review-resolve/README.md)
  works through a run's findings, records each as fixed, invalid or deferred,
  and closes the run.
- `/review-pane` opens a pane beside the chat. In it you can start a review,
  picking files and folders from the project's tree, and follow a run's live
  severity counts, findings and their detail. It opens only when you type the
  command.
- [`/review-terminal`](#in-a-terminal) puts the same in a terminal of its own, such
  as one beside your editor. There you also decide on findings, and hand a new
  review to a Claude chat that is open.

A review can also do more than read a change once:

- [Let a Claude session start reviews](#let-a-session-start-reviews) by itself, once you
  allow it, such as one that coordinates several agents.
- [Take a second look](#take-a-second-look) at only what changed since a review.
- [Have two reviewers](#two-reviewers-blind-to-each-other) look at the same, blind to each
  other, and compare what they found.
- [Let the reviewer run the program](#let-the-reviewer-run-the-program), and not only read it.
- [Say how to build, or not to](#say-how-to-build-or-not-to), while your computer is needed for something else.
- [See what reviews cost](#what-reviews-cost), beside what they found.

The skills are also named with the plugin's prefix,
`/adversarial-review:adversarial-review` and
`/adversarial-review:adversarial-review-resolve`, which reach them if another
command takes the short name.

## Install

Install from GitHub, no clone needed:

```bash
claude plugin install adversarial-review --marketplace richATavail/ai-plugins-skills
```

or, inside Claude Code,
`/plugin install adversarial-review --marketplace richATavail/ai-plugins-skills`.
It loads in the next session, or after `/reload-plugins`. It needs Claude Code
2.1.348 or later and nothing else. To update it:

```bash
claude plugin marketplace update richatavail
claude plugin update adversarial-review@richatavail
```

On a computer that had it before December 30, 2026 the marketplace has
[its former name](../README.md#its-former-name): write `plugins-skills` for `richatavail` there.

Then run `/reload-plugins` in each chat that is open. In a chat where Claude used the plugin's tools before the
update, type `/compact` after that: Claude Code keeps a tool's description until then, so Claude would not know of
new options. A new chat has them at once.

The install name is `adversarial-review@richatavail`: the marketplace is
`richatavail`, not the repository's name. [`../README.md`](../README.md)
covers older Claude Code, updating, the `No marketplace by that name` error,
and working from a checkout.

### Systems

| System | |
|---|---|
| macOS 11 or later, Apple silicon or Intel | Works |
| Windows 11, Intel or AMD | Works, also where Claude has only PowerShell |
| Windows, ARM | Its tests pass; not tried by hand |
| Linux, Intel or AMD, or ARM | Its tests pass; not tried by hand |

To review a change takes git; to review existing code does not. The plugin carries a
program of its own for each system, which keeps the runs. It sends
nothing anywhere. For a project on a Windows shared folder (`\\server\share`) the pane
shows no reviews, since Claude Code lets no plugin read one.

## Begin

After some work of yours or of Claude's, type:

```
/adversarial-review
```

It asks a few questions: what to review, what must be true if you have such a goal, and which model reviews. Then a reviewer
reads the change, which takes some minutes, and you get its findings.

- **Follow it** in [the pane](#the-pane) with `/review-pane`, or [in a terminal](#in-a-terminal).
- **Then settle the findings,** in the terminal or with `/adversarial-review-resolve`, which goes through them with you.
- **Existing code** is reviewed with `/adversarial-review --path src/billing`, without any change.

[All its options](skills/adversarial-review/README.md#use) are in the skill's own README.

## Let a session start reviews

By default only you start a review. A Claude session that coordinates other work can do so
too, once you allow it in your own `~/.claude/adversarial-review.toml`:

```toml
[agents]
may_start = true
# Or only in some projects, with all their worktrees:
# projects = ["~/work/harbor-app"]
# What it may ask for beyond the default model and effort:
# models = ["opus", "sonnet"]
# efforts = ["medium", "high"]
# Whether it may pass on what the writer's own checks said:
# may_give_checks = true
```

Then say in the project's `CLAUDE.md` when you want one, for example:

```markdown
When an agent has finished a piece of work, have it reviewed before it is merged: call
`mcp__adversarial-review__review_start` (load it with ToolSearch) for its worktree, launch the
agents it gives, and act on the findings. One review for each piece.
```

So that the writer can go on meanwhile, have it ask for what is staged (`"scope": "staged"`), a
commit, a tree or a patch. The reviewer then reads
[a copy](skills/adversarial-review/README.md#reviewing-an-exact-state), which you allow once, and a
stack of patches gets a review for each.

- It names the model, the effort and the number of agents at each start, one agent for a
  change. The report says that a session started it.
- **It costs what your own reviews cost**, and nothing limits how many a session starts but what
  you tell it. `deep` reviews stay yours to start.
- A setting in a project's own files does not count here, since they may come with a clone.
- To take the leave back, delete the table or set `may_start = false`. A running review
  goes on.

It is a permission and no lock: a session that ignores its instructions can launch agents
without this plugin.

## Keep the reviews of all worktrees together

Each worktree has reviews of its own, which go when it is removed. To have those of a repository in one
place, its main checkout, set this in your own `~/.claude/adversarial-review.toml`, or in the main
checkout's `.claude/adversarial-review.toml`:

```toml
[runs]
place = "main"       # or "worktree", as shipped
```

- **A review outlives its worktree.** Its files are then shown from the main checkout, which is said, since
  they may differ there; for an [exact state](skills/adversarial-review/README.md#reviewing-an-exact-state)
  the code is that of the copy, while there is one.
- **The pane and the terminal view show all of them**, each with what its worktree has checked out.
  Those from before are shown where they lie; nothing is moved.
- **Any worktree will do** to settle a finding or close a review.
- **Every worktree goes by the same setting**, so one in a worktree's own copy of the project's file does
  not count. You are told if there is one that says otherwise.
- **`git clean -fdx` in the main checkout** deletes the reviews of all worktrees.
- **A session that was started in another worktree** has the reviews outside of its folder, and Claude
  Code asks before a reviewer reads its brief there. One started in the main checkout does not. To
  allow it once, name the main checkout's `.adversarial-review` in `permissions.additionalDirectories`.
- **Taking the setting back** moves nothing either. Reviews that lie in the main checkout go on
  being of their worktree, but are then found only from the main checkout.
- A repository without a main checkout, such as a bare one, keeps to one place for each worktree, and
  says so when a review starts.

## Take a second look

After a serious mend, have what changed since a review looked at, rather than everything again:

```
/adversarial-review --staged --since 20261226T054936Z-9773fe2
```

A session gives the run as `since` to `review_start`. A fresh reviewer gets the change since the state that review saw,
and what was found there as a list to check off: each is gone, still there, or cannot be told, with the reason.

- **It isn't told what became of a finding,** only what the defect was. Those marked invalid are left out.
- What is still there is also a finding of the new review, so you need only settle that one.
- **After a merge, give `--base` as well** to have only the mend looked at: `--staged --since <run> --base HEAD`, where `HEAD` is the merge.
  The earlier findings are checked off all the same. The review says how much came in between and is not looked at. Without `--base` you are
  told which merges are in the change, how much they brought, and which base leaves them out.
- **After [two blind reviews](#two-reviewers-blind-to-each-other)** name either: the findings of both are checked off, the other's marked `B-`.
- It works for reviews of an exact state (`--staged`, `--commit`, `--tree`, `--patch`), and for some weeks: git removes
  a state that nothing refers to any more.

### Two reviewers, blind to each other

Two reviewers find more than one: each tends to see something real that the other doesn't. For a change that can lose data or can't be
taken back, have both look at the same state:

```
/adversarial-review --staged --second careful
```

`careful` is a [profile](#configure) of yours, with another model or effort. A session gives `second` to `review_start`.

- **Both are asked the same,** by the first one's checklist and documents. Only the model and the effort are of the second's profile.
- **Or give the second a goal of its own,** which suits a large change: `--goal "The rule holds in every case." --second-goal "A person understands
  every message."` Without `--second` it has the first one's model and effort. The comparison then shows what each was asked.
- **Two reviews that you started apart** can be compared as well, if they are of the same state, base and paths: ask Claude to compare them. Each keeps
  one partner. With three, Claude still tells you how any two compare.
- **You get two whole reviews and a comparison:** found by both, only by one, only by the other, with what became of each and
  what each review cost. It is in both reports and in the terminal view.
- **The session that read both decides which findings are the same.** The program only points out those at about one place.
- **Neither is told of the other.** Nothing can keep an agent from reading another folder, so the comparison says whether one
  came across the other's name. While they are at work neither one's folder names the other.
- Each review is settled by itself. It costs a second review, and works for an exact state, not with `deep`.

### Ask about places

You may know where a change is delicate. In the brief that would steer the reviewer, so it is told only once it has concluded by itself:

```
/adversarial-review --staged --look-at "totals(): what of a sum past the largest number?" --look-at "the lock in save()"
```

It then looks there and concludes again. The report has both conclusions, and marks the findings that came of asking. Ask, and do not say that something is right or
done. A session gives them as `look_at`.

### Pass on the writer's own checks

A reviewer that only reads can't see that a test fails. A session may pass on which checks the writer ran, as `checks`, once
you allow it in your own `~/.claude/adversarial-review.toml`:

```toml
[agents]
may_give_checks = true
```

The reviewer then sees the commands and what the failed ones showed. That the others passed stands only in the
report, since it is what a writer hopes to hear confirmed.

## Let the reviewer run the program

A reviewer finds more when it can run what it reviews on small projects of its own. For an exact state, say
how it is built:

```
/adversarial-review --staged --build "cargo build --release" --program target/release/harbor
```

A session gives the same as `program` to `review_start`. What a project always needs goes into your own
`~/.claude/adversarial-review.toml`, and `--no-program` leaves it out once:

```toml
[[programs]]
project = "~/work/harbor-app"    # with all its worktrees
build = "cargo build --release"  # run in the top folder of the reviewer's copy
path = "target/release/harbor"   # where the program is then
kind = "release"                 # or "debug", whose times say nothing
use = "asked"                     # only when a review asks for it; "always" as shipped
```

- **With `use = "asked"`** it waits until you give `--program` without a path, or a session `program` with `set: true`.
- **It is built in the reviewer's copy,** so a program that somebody left behind is not taken for it. The plugin runs
  nothing itself: the reviewer does, and Claude Code asks you as for any command.
- **A program that is there already** goes with `--program <whole path> --built-from <commit or tree>`, which is
  refused unless that is the state under review. You are told if it was replaced meanwhile.
- **Trials stay with the review,** in `trials/` in its folder, so that a mend can be tried on them. The report says how much
  there is. Deleting the review deletes them.
- **Only your own settings name commands,** never a project's, which may come with a clone.
- All folders and worktrees of a repository are one project here: of two entries for it the first counts, and you are told.
- What is built goes when the review ends: all that git ignores in the copy is removed then. See
  [what a review holds on disk](#what-a-review-holds-on-disk).

## Say how to build, or not to

A reviewer of an exact state may build and test in its copy, where a build starts from nothing. What makes that quicker or
gentler on your computer goes into your own `~/.claude/adversarial-review.toml`:

```toml
[[building]]
project = "~/work/harbor-app"    # with all its worktrees
how = """
Use at most 4 jobs: cargo build -j 4.
Set RUSTC_WRAPPER=sccache.
"""
folders = ["~/.cache/sccache"]   # what a build may write to besides the copy
```

The lines go into the brief of every review of that project as you wrote them.

- **`--no-build`** has a reviewer build and run nothing, for when your computer is needed for something else. A session gives
  `building: "none"`. It works for every kind of review. What the reviewer could not run stands under what was not checked.
- **It is said to the reviewer, not enforced.** Claude Code asks you as for any command, and you have to allow such a folder there too, in
  `permissions.additionalDirectories`.
- **Don't have reviewers share a `CARGO_TARGET_DIR`:** one would overwrite the program that the other tries. A compiler cache such as
  `sccache` is safe to share.
- Only your own settings hold such lines, never a project's. Of two entries for a repository the first counts, and you are told.

## What reviews cost

Each review keeps the tokens that its reviewers used, and says what they cost and how long it took: in
its report, in the pane and in the terminal view. There `$` shows all reviews of the project side by
side, by model and by profile:

```
 By model                  reviews  real  high  medium  low  false  open   cost   each  time each
 opus at high effort             6    31     4      14   13      1     2  $6.86  $1.14      4 min
 sonnet at medium effort         5    11     3       5    3      0     0  $0.87  $0.17      1 min
```

- **Real** is a finding that was fixed or put off, **false** one that is invalid. An open one counts
  for neither, so record what became of them.
- **"quick, asked as data"** under "By profile" is the second of [two reviewers](#two-reviewers-blind-to-each-other):
  it had the model and effort of `quick`, but the checklist and documents of `data`, the first one's profile. It has
  a row of its own, so that what those found is not put down to `quick`.
- **It is a price by Anthropic's list**, not your bill: a subscription, a discount or fast mode is not known here.
- **Only the reviewers are in it**, not the session that starts them and acts on what they found.
- **What is missing is said.** Reviews from before 0.14.0 are "not recorded", and one whose chat was
  closed is known in part.
- **Prices are settings with a day.** A review has the price of its day. To add one, such as for a new
  model or another provider, put it in your own `~/.claude/adversarial-review.toml`; a project's do not count:

  ```toml
  [[prices]]
  model = "claude-opus-5-6"   # its whole name
  since = 2027-03-01          # counts from this day
  input = 4.0                 # dollars for a million tokens
  cache_write = 5.0
  cache_read = 0.2
  output = 20.0
  ```

## Claude's tools

A review and what follows it use five tools of the plugin's, which Claude loads when
it needs them:

| Tool | Does |
|---|---|
| `review_start` | Starts a review by a session itself, [where you allow it](#let-a-session-start-reviews) |
| `review_target` | Says what a review of existing code would cover; changes nothing |
| `review_run` | Starts and finishes runs, records what became of findings, closes runs |
| `review_note` | Adds to a run what its reviewer found, checked, did not check and concluded |
| `review_delete` | Deletes a closed run |

They write only to [`.adversarial-review/`](#where-reviews-are-kept) in the project,
and two lines to the repository's own `.git/info/exclude`, so that git passes over the
runs. A review of an [exact state](skills/adversarial-review/README.md#reviewing-an-exact-state) also
writes a copy of the tracked files to `~/.cache/adversarial-review/`, and may add objects to the
repository's store, as `git stash` does; git clears those away in time.

## Configure

Settings are read in layers, each overriding the one before it key by key:

1. `skills/adversarial-review/config.toml`, the defaults the plugin ships. Do
   not edit it: an update replaces it.
2. `~/.claude/adversarial-review.toml`: your own defaults, for every
   repository. It takes the same keys as the shipped file.
3. `<repo>/.claude/adversarial-review.toml`: a project's defaults, which may be
   committed.
4. `<repo>/.claude/adversarial-review.local.toml`: personal overrides for one
   checkout, never committed. In a linked worktree the main checkout's counts too, below the
   worktree's own, so you need not copy it.
5. The command's arguments.

To learn why a value is as it is, ask Claude for the review settings: they name the file behind each one that you or the project changed.
In a terminal, `~/.claude/adversarial-review/bin/adversarial-review settings` prints the same, and foreman's view
[shows and changes them](../foreman/README.md#seeing-what-is-set) with `,`.

A wrong value is refused with its file and key, and a key that does nothing is named at the
start of a review. If you do not know where to begin, [let Claude help you decide](#let-claude-help-you-decide).

They set the models offered, the default model and effort, the default scope, the `deep` dimensions, paths to
leave out, extra documents the reviewer must read, and the editor the pane
opens findings in (`[pane].editor`).

**Effort** is how hard the reviewer thinks, by Claude's own names: `low`, `medium`, `high`,
`xhigh`, `max`. A review asks for it after the model. The default is Opus at `high`:

```toml
[defaults]
reviewer_model = "opus"
reviewer_effort = "high"
verifier_effort = "medium"   # for deep; not asked for
```

**A profile** is a name of yours for choices you make together often, for
`/adversarial-review --profile file-format`. What it leaves out is as in `[defaults]`:

```toml
[profiles.file-format]
effort = "max"
checklist = "compatibility"
documents = ["docs/format.md"]

[checklists.compatibility]
old-files = "Whether files of every earlier version still open."
```

One is shipped, `plan`, which reviews a plan or a design by a checklist made for that:
`/adversarial-review --path docs/plan.md --profile plan`.

### Let Claude help you decide

You need no settings to begin. When you want to know which are worth it for you, paste this into a Claude session in your project:

```text
Help me decide how to configure the adversarial-review plugin for this project and for me.
Change nothing until I say yes to the exact text.

First find out, without asking me:
- Read the plugin's README.md and skills/adversarial-review/config.toml, the shipped defaults. They are in
  the newest version's folder under ~/.claude/plugins/cache/*/adversarial-review/. Suggest
  only options that are named there.
- Load mcp__adversarial-review__review_run with ToolSearch and call it with {"action": "settings"}, and with
  {"action": "list"}. They say what is set, in which file, and which reviews there were.
- Look at this project: its size and languages, how it is built and tested and how long that may take, which
  documents say how the code has to be, what is generated or copied in, and whether it has worktrees.

Then tell me in a few lines what you found, and ask me only what you cannot know, such as:
- what a mistake here would cost, and what I want to spend on reviews;
- whether you or other sessions may start reviews by themselves, or only I;
- whether anything keeps this computer from running builds beside my work.

Then go through the options that matter here, the most useful first, and leave out the rest. For each one say
in plain words what it changes for me, what it costs or risks, and what you recommend and why. Say so where
the default is right. Consider at least: model and effort, documents the reviewer must read, paths to leave
out, how reviewers build or run the program, where reviews are kept, sessions that start reviews, and whether
reviewers may read their copies.

At the end show me the exact lines for each file, and why they go there: ~/.claude/adversarial-review.toml for
me in every project, .claude/adversarial-review.toml for everybody in this project, or
.claude/adversarial-review.local.toml for me in this project only.
- Lines under [agents], and permissions in Claude Code's settings.json, are for me to add by hand.
- Write the others only after my yes. Keep what is in the files already.
- When all is in place, call settings again, and tell me of each key in "unknown" and whether each value now
  comes from the file we meant.
Do not start a review.
```

It reads your project and asks a few questions. It costs what any such chat costs, and starts no review.

A **checklist of your own** has the reviewer look for what goes wrong in your project in particular. This helps you write one:

```text
Help me write a checklist and a profile for the adversarial-review plugin, for what goes wrong in this project in
particular. Change nothing until I say yes to the exact text, and start no review.

First find out, without asking me:
- Read "Configure" in the plugin's README.md, and skills/adversarial-review/ with its README.md and config.toml, for what a
  review looks for already. They are in the newest version's folder under
  ~/.claude/plugins/cache/*/adversarial-review/.
- Load mcp__adversarial-review__review_run with ToolSearch, and call it with {"action": "settings"} and
  {"action": "list"}, and with "find" and a run's ID for the findings of past reviews here: which were real, and which
  kinds came more than once.
- Look at the commits that mended something in the last months, and at the documents that say how the code has to be.

Then show me what went wrong here more than once or would cost the most, each with where you saw it. Ask me what I am
most afraid of that is not in there.

From that propose a checklist of at most eight lines. Each is one thing that a reviewer can check in the code, in words
that name this project's own parts. Leave out what a review looks for already or our own tools and tests find already, and say
which those are. Propose a profile that uses it, with the documents to read, and with a model and an effort only where the
default is not right. Say what a review with it would cost more, if you can tell from past ones, and else that you cannot.

Show me the exact lines and whether they belong into .claude/adversarial-review.toml, for everybody in this project, or
~/.claude/adversarial-review.toml, for me. Write them after my yes, and keep what is in the file. Then call settings again,
tell me of each key in "unknown", and give me the command that starts a review with the new profile.
```

## The pane

Type `/review-pane`. With no review in the project it offers a new one;
otherwise it shows the latest run. The pane
polls the run folder every two seconds, so findings appear as the reviewer
writes them. Several reviews can be at work at once: the status line adds them up, the pane
says how many more there are, and you are told when each ends. One that starts takes the pane
only once the one you see is over, and never from one you picked. One in which nothing has
changed for 10 minutes, or 45 where the reviewer has a copy to build in, no longer counts as at work: its chat was most likely closed. End it in the
terminal view. Give it the keyboard with ctrl+x then tab. The keys:

| Key | Does |
|---|---|
| `n`, `p` | Next or previous finding |
| `h`, `m`, `l` | Limit the list to high, medium or low severity, without what is older than the change (press again to clear) |
| `c` | Show or hide why the reviewer concluded what it did, and what it did not check |
| `o` | Open the selected finding's file and line in your editor |
| `r` | Open the list of recent reviews (press again to close) |
| `w` | Start a new review (see below) |
| `x` | Delete the run on screen, when it is closed (asks first: `y` deletes, `x` cancels) |
| `0` to `9` | Pick the latest run, or a numbered run from the chooser |

The editor is Zed if it is installed, else IntelliJ IDEA, else VS Code. Set another in
your own `~/.claude/adversarial-review.toml`:

```toml
[pane]
editor = "C:\\Tools\\my-editor.exe"
```

Those editors open the file within its project, which opens first if it is not open yet. JetBrains'
IDEs and Android Studio (`"studio"`) get the folder whose build the file belongs to, and ask once
per folder whether you trust it.

A project's files can choose only among Zed, JetBrains' IDEs, Android Studio, VS Code, Cursor, VSCodium
and Windsurf, by name such as `"idea"`, since they may come from somebody else. One that you did
not set yourself gets the file alone, without its project. On
Windows an editor's `.exe` is started, never a `.cmd` or `.bat` file.

### Turning the reviews off

`/review-pane off` turns them off for all your projects: Claude has no tools for them, no reviewer is followed, and the pane is
gone. The two skills stay in Claude Code's list and say that they are off. `/review-pane on` turns them on again. Both
hold in new sessions, and in an open one after `/reload-plugins`. No review is deleted. It is for when
[foreman](../foreman/README.md), which needs this plugin, is to work without it.

### Starting a review from the pane

Press `w` (or just open the pane, when there are no runs) and choose:

- **changes** (`b`): starts `/adversarial-review`, which asks in the conversation what
  to compare.
- **files and folders, as they stand** (`f`): opens the project's tree.

```
Choose what to review: 2 picked · 1 excluded
[ ] whole project
[ ]   node_modules/ ▸ open (build output or dependencies?)
[+]   src/ ▾ close
[-]     generated/ ▸ open
 +      main.ts
[ ]   tools/ ▾ close
[+]     cli.py
```

Move with the arrow keys or the mouse. Enter on a name picks it, then excludes
it, then clears it. `o` opens or closes the folder you are on, as does clicking
`▸ open`. Brackets hold a mark you set, and
a mark without them comes from a folder above.

Picking a folder does not bring in likely build output and dependencies, files git
ignores, repositories inside it, or, outside git, hidden folders. They stay
unmarked in the tree; pick one yourself to have it reviewed. Paths your
configuration ignores are left out too, though the tree does not show that.

Before a review starts, the confirmation names what is skipped because git
ignores it, and the report's Coverage section does so afterward.

| Key | Does |
|---|---|
| `o` | Open or close the highlighted folder |
| `s` | Start the review: the conversation asks for the goal and models, and to confirm |
| `e` | Put the command in your prompt instead, to add a `--goal` or change a path |
| `d` | Turn the `deep` review on or off |
| `c` | Clear the selection |
| `w` | Go back |

The selection stays until its review starts, so you can return to it if you
choose "Change the selection". It is not saved when the session ends.

## In a terminal

Type `/review-terminal` once in Claude Code. It puts the plugin's program at a path that
stays, `~/.claude/adversarial-review/bin/`, says how to start it, and suggests a short
name, `reviews`. The plugin keeps that copy up to date. Then, in any folder of a project:

```bash
reviews view
```

It shows the project's reviews, the newest first, and a running one fills in. Enter opens
one at its findings, the worst first. Each stands beside what goes wrong and how that was
confirmed, with the code across the bottom.

```
 Reviews  harbor-app › Dec 23, 10:48 PM                    2 high  1 medium  1 low
                                      │
  An order is charged exactly once    │  F1  high, confirmed          edge-cases
  4 open                              │
                                      │  A retry charges the card a second time
  High                             2  │
   ● F1  A retry charges the card a   │  The bank takes the charge, but its answer is
         second time                  │  lost on the way. The loop tries again with a
   ● F4  A refund of 0 is sent        │  new key, so the bank takes the money twice.
                                      │
  Medium                           1  │  1  Fixed         the code handles it now
   ● F2  A lost reply leaves the      │  2  Not a defect  with the reason
         order unpaid                 │  3  Later         with where it went
──────────────────────────────────────┴───────────────────────────────────────────
  src/checkout/charge.ts:42   o opens it
  41   for (let n = 0; n < TRIES; n++) {
 ▸42     const paid = await bank.charge(card, newKey())
  43     if (paid.ok) return paid
 1-3 decide   o open in editor   u all reviews   n new review   ? help   q quit
```

| Key | Does |
|---|---|
| Arrows, `j`, `k` | Move |
| Enter, `u` | Open a review, or go into a finding; go back up |
| `1` `2` `3` | The finding is fixed, no defect, or for later, with a line of words |
| `4` | Open a finding again |
| `o` | Open its place in your editor |
| `c` | Close a review in which nothing is open, or open it again |
| `x` | Delete a closed review, or end one whose chat was closed (asks first) |
| `n` | A new review |
| `a` | All reviews again, where foreman opened the view at those of one piece |
| `$` | What the reviews [cost](#what-reviews-cost), beside what they found |
| `s`, `v` | Show what is done; put the details beside the list or beneath the row |
| Esc | Go back a step; back to foreman where that opened the view |
| `?`, `q` | List the keys; quit |

While you type a word on a finding, a click puts the cursor somewhere else, Option or Ctrl with ← → goes a word, and
Ctrl-Z takes back a change: [the same keys as in the ledger](../../../ledger-pane/README.md).

The mouse works too: click a row, a number, a key, or the finding's place. Drag over text to copy it, code without the
numbers beside it; `y` copies all of a finding. [How copying works](../../../ledger-pane/README.md#copy-text), also over SSH.

### Handing a review to a chat

Press `n` and choose what to review: this branch, what is not committed, or files and
folders. In the project's tree Space picks one, then leaves it out, then clears it; Enter
opens a folder, and `d` makes the review deep. Beside it stand the Claude chats that are
open in the project, in Zed or in Claude Code, with how each began. Press a chat's number
and go to it: Claude asks there for the goal and the models, and has you confirm before
anything runs. A chat that is at work begins once it is done.

- If the chat does not take the review within 30 seconds, or you press `x`, it is taken
  back, and nothing starts later.
- With no chat open, `1` starts Claude Code in the same terminal with what you picked, and
  the view comes back when you leave it. Or copy the command and paste it in a chat.
- A chat is listed when it has this plugin, 0.9.0 or later, and was started in the same
  repository. What you picked goes through `~/.claude/adversarial-review/handoff/`, never
  through the project.

### Its looks

The colors are your terminal's. To change them, copy the
[example](https://github.com/richATavail/ai-plugins-skills/blob/main/adversarial-review/view.example.toml)
to `~/.claude/adversarial-review/view.toml` and edit it with the view open: a change shows
at once. The example has every setting, with what each colors. Without a download, this
starts the file from what is in force:

```bash
reviews view --looks > ~/.claude/adversarial-review/view.toml
```

`layout` is `auto`, `side` or `stacked`, and `background` is `transparent`, `opaque` or a color.
With the plugin foreman you [pick them from a list](../foreman/README.md#colors) instead.
Under `[colors]` each part has a tag: `top`, `list`, `detail`, `field`, `keys`, `border`,
`heading`, `muted`, `selected` and `error` mean the same as in
[`ledger-pane`](../ledger-pane/README.md), so you can copy those from there. `high`,
`medium`, `low`, `running`, `done`, `answered`, `place`, `code`, `cited`, `picked` and
`excluded` are this view's own.

## Finding a past, resolved or running review

The pane shows one run at a time, the latest by default. Press `r` for the
eight most recent, one row each:

```
1: Oct 9, 3:11 AM · 1 open · The goal of this review is to review the updat… ◂
2: Oct 8, 9:00 PM · resolved · branch chore/linux-gate-fixes against main
```

A row gives when the run started (your local time), where it stands (`running`,
`N open`, `deferred` or `resolved`) and what it was asked: its goal, else its
scope. `◂` marks the one on screen. Press its number to open it, or `0` for the
latest. The pane header says "Press r to switch" whenever more than one run exists.

A run shows `closed` once it has been closed (see the review skill's README). Only a closed run can be deleted from the pane: `x` appears next to the
keys then, asks you to confirm, and removes just that run's folder. The pane
never closes a run itself.

To list every run, including older ones, with the same states, use
`/adversarial-review-resolve --list` (or `--list-pending`, `--list-resolved`).
That is a command typed at the Claude Code prompt, not a pane key.

## Where reviews are kept

Each review has a folder of its own in the project it is of. Nothing is kept anywhere else, but
for the copy that the reviewer of an exact state reads, until that review is closed:

```
<project>/.adversarial-review/
  current                      the name of the newest review
  20261223T224816Z-1a2b3c4/    a review: when it began (UTC), and at which commit
    run.json                   what was asked, how it stands, and whether it is closed
    findings.jsonl             the findings, one a line, with what became of each
    checks.jsonl               what was checked, and what came of it
    not_checked.jsonl          what was not checked, and why
    followed_up.jsonl          what somebody did about that
    conclusions.jsonl          whether it can go in, by each reviewer
    report.html                the report, made from the files above
    change.patch               for an exact state: the change that was reviewed
    earlier.jsonl              for a second look: what was found before
    rechecks.jsonl             the same: what became of each
    writer_checks.jsonl        what the writer states of their own checks
    costs.jsonl                the tokens its reviewers used
    trials/                    small projects its reviewers tried things on
```

A review of files and folders also has `scope.txt` and `parts/`, the files it was given to
read; `coverage.jsonl`, those it did read; and `left_out.jsonl` and `git_ignored.jsonl`,
those it was not given. An empty `lock` keeps two programs from writing at once. While a
review is at work, `aside-<review>.json` beside its folder may hold what its reviewer is not to know yet.

- **The project** is the git repository, whichever of its folders you are in. Each
  worktree has reviews of its own, which go when the worktree is removed, unless you
  [keep them together](#keep-the-reviews-of-all-worktrees-together). Without git it
  is the folder Claude was started in or, when you picked something outside of that, the
  folder that holds what you picked.
- **Git passes over the folder**, by a line in the repository's own `.git/info/exclude`, so
  reviews are not committed or shared. `git clean -fdx` deletes them, as it does all that
  git ignores.
- **To delete a review**, close it first, with `c` in the terminal view or
  `/adversarial-review-resolve`, and then press `x` in the terminal view or the pane. To
  delete all of a project's, open and closed, delete `.adversarial-review/`.
- **To change a finding**, use the terminal view or `/adversarial-review-resolve`, not an
  editor: they keep the report in step.

Those copies are in `~/.cache/adversarial-review/`. One whose review is gone, as with a removed
worktree, is deleted at the next review of an exact state.

What is yours and not a project's is in `~/.claude/adversarial-review/`: `bin/`, the
program that `/review-terminal` put there; `view.toml`, how the terminal view looks; and
`handoff/`, files that last seconds while a review is handed to a chat. Your defaults for
reviews are in `~/.claude/adversarial-review.toml` ([Configure](#configure)).

### What a review holds on disk

The copy that the reviewer of an exact state reads stays until its review is closed, since the code beside the
findings is shown from it. So that this does not fill your disk:

- **When a review ends, what git ignores in its copy is removed**: build output, mostly. What git tracks stays, and
  so does any other file that the reviewer wrote there. Your own folders are not touched, nor are the
  reviewer's trials in the review's folder.
- **The end says how much is held**, in the review's folder and in the copy, and what was removed. The report and the
  terminal view show it as well. A session that lists the reviews learns what each holds now.
- **What was missed goes at the next review of an exact state**, as after a review that you ended yourself, or
  one from before 0.18.0. A review that is still running keeps all of it, but
  one that you ended yourself counts as over, even if its reviewer is still at work.
- **Closing a review** removes its copy whole.

## Going back

Version 0.7.1 was the last with Python scripts, and works on macOS and Linux with
Python 3.12. It and this one read each other's runs. To go back:

```bash
claude plugin marketplace remove richatavail
git clone https://github.com/richATavail/ai-plugins-skills && cd ai-plugins-skills
git checkout f462f93
claude plugin marketplace add "$(pwd)"
claude plugin install adversarial-review@plugins-skills
```

## Files

- `skills/adversarial-review/`: the review skill. Its `DESIGN.md` is the plan
  the plugin is built to; `TESTING.md` says what was checked.
- `skills/adversarial-review-resolve/`: the resolve skill.
- `hooks/handoff.ts`: what the terminal view hands to a chat; `hooks/terminal.ts`: what
  `/review-terminal` says.
- `hooks/summary.ts`: reading a run folder into the view the pane draws;
  `hooks/tree.ts`: the new-review tree and the command it builds. Both are pure,
  with tests beside them. `hooks/register.tsx` is the engine wiring, and
  `hooks/register.test.tsx` presses the screens. `hooks/tools.ts` describes Claude's
  tools.
- [`adversarial-review/`](https://github.com/richATavail/ai-plugins-skills/tree/main/adversarial-review)
  at the top of the repository: the program's source.
- `DEVELOPMENT.md`: checking a change.
