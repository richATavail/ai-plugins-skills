# Foreman: the settings of all three tools on one page

Proposed and approved on 2026-12-29 (D-MKRN): all three steps, one after the other, showing first.

## Why

foreman, the ledger and the reviews are each set in files of their own, up to three
per tool, one over the other. To learn what holds in a project, and why, one has to
know the files and read all of them. `foreman settings` prints foreman's result, but
not which file each value comes from; the reviews tell it only through Claude.

## What the person sees

`,` in foreman's view:

```
Settings in harbor-app                                    changed: 5   all: 74

foreman
▸ limits       other_minutes      240                   this project, for all
  context      tell_at            30, 45                you, everywhere
  machine      wait_minutes       10                    default

Ledger
  options      retention_days     90                    you, everywhere

Reviews
  defaults     reviewer_effort    max                   you, in this project
               instead of: high (this project, for all), high (default)

not understood
  .claude/foreman.toml            [limits] ohter = 5    there is no such setting
```

- It begins with what is not the default. `s` shows all, `/` searches.
- Each line says where the value comes from: **you, everywhere**; **this project, for
  all**, which is in git; **you, in this project**; or the default. Beneath the selected one
  are the values it replaces, and one sentence on what it does.
- What a file has that a tool does not understand, or may not take from a project,
  is at the end with its file.
- Enter or `o` opens the file at that line in the editor.
- The page is for the person. Agents get nothing new.

The same words are used for the ledger, whose options Claude Code keeps, with its trackers
and its looks in files of their own.

## Step 1: showing

Only reads. Each tool tells its own settings with where each comes from, so no rule
on layers is written twice. As the programs of the ledger and the reviews are in
foreman, nothing needs to be started for it.

A test holds every setting to having its sentence, so that none is missing from the page.

## Step 2: changing

`e` on a line:

```
reviewer_effort     low  medium  high  xhigh  [max]
for                 [me, everywhere]   me, in this project   all in this project
writes              ~/.claude/adversarial-review.toml
                    - reviewer_effort = "high"
                    + reviewer_effort = "max"
y writes it   Esc leaves it
```

- What is written is shown first, and only that line changes: comments and order stay.
- A value the tool would refuse is refused here, by the same rule.
- A setting that may stand only in the person's own file offers only that one. These
  are the ones that start programs or concern the computer, since a project's file
  can come with a clone.
- A file changed meanwhile is not overwritten; the page reads it again.
- The ledger's three options are Claude Code's. They are shown with the command that
  changes them, `/plugin`, and not written by foreman.

**What building it showed.** The keys changed with the review of all of them (D-GJW0): Enter changes a setting, `o` opens its file,
and `a` shows all. The value is typed or picked first, and then for whom. Whether a file may set it can depend on the value:
a project's file may lower a limit and not raise it. So all are offered, and one that does not count is
refused in the tool's own words. To know that, the tool reads its settings as if the file held the new text already.

## Step 3: giving settings to a project, or another computer

Most of an export is there already: `.claude/foreman.toml` and
`.claude/adversarial-review.toml` are in the project's git, and whoever clones it has
them. What is missing is a way to bring one's own settings into them. So:

- **`x` gives the project what is mine.** A list of the person's own settings that
  differ from the project's, each to be ticked. After a `y` the ticked ones are
  written into the project's files, not committed.
- **`foreman settings --export <file>`** writes the same choice into one file, for
  another computer. `--import <file>` shows what would change, and writes after a
  yes.

**What never leaves:** paths outside the project, keys, commands and programs, what is for
one computer (memory, cores), costs, and looks. Not by searching for what looks private:
each setting carries in the code whether it may go along, and a new one that does not say
so does not. What stays behind is listed with the reason.

**What building it showed.** The key is `g`, as in giving, and not `x`: `x` ends something elsewhere, and is proposed for just that in
foreman. A checklist, a reminder and the like are in the person's own words and may hold anything, a key too. In the page
they are marked, and the file gets them only with `--with-words`. What agents may do by themselves stays too. An
import goes by the same list, since such a file can come from anybody.

## Ways to do it

1. **One page in foreman, in three steps** (recommended). It is where all three meet.
   Each step is of use by itself.
2. A page in each of the three programs. Whoever uses only the ledger would have it
   too, but it is three times the work and no overview.
3. Only the command: `foreman settings` tells where each value comes from. Small, but
   nothing can be changed or found from there.

For whoever has only one of the tools, step 1 also gives the ledger's and the reviews'
programs a command `settings` that prints theirs with where each comes from.

## Not in it

Settings of Claude Code or of other plugins, permissions, the switches that turn a tool
off (`/ledger off` stays the way), and settings changed by an agent through this page.

## How it is checked

- Made-up homes and projects with each layer present and missing, a local file that is in
  git by mistake, a setting that is misspelled, one that a project may not set.
- That the page and the tool itself agree on every value.
- For changing: that all else in the file is the same byte for byte.
- For an export: every setting set to a value with a made-up path, key and command; none of
  them may be in the file.
