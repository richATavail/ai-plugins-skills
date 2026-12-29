# Foreman: the project's worktrees

Proposed and approved on 2026-12-29 (D-25DC): the page first, then deleting as a second step.

## Why

Agents work in worktrees of their own, and each worktree gets build folders of its
own. Once the work has landed, nobody looks at them again. On the Mac this was
written on, the six worktrees of one project held about 290 GB, nearly all of it build
folders, on a disk that was nine tenths full. Five of the six had no open work.

git lists worktrees, but does not say whose they are, whether the work in them
landed, or how large they are.

## What the person sees

`w`, in foreman's view:

```
Worktrees of harbor-app                               git: now · sizes: 2 min ago
6 worktrees, 293 GB, of it 292 GB build folders            disk: 173 GB free

                                                      last commit     all   build
In use
▸ harbor-app-search    fix/index-order   W-11 Index    8 h ago      77 GB   77 GB

Has work that is only there
  harbor-app-emoji     feat/emoji        nobody        5 days ago    0 GB    0 GB
                       11 files not committed

Free: landed, and nothing uncommitted
  harbor-app-wave      wave/1228-3       wave 1228-3   8 h ago      78 GB   78 GB
  harbor-app-docs      fix/glob-ring     W-08 Docs     17 h ago     56 GB   56 GB
  harbor-app-keys      fix/wipe-keys     W-10 Keys     8 h ago      44 GB   43 GB
  harbor-app-html      fix/main-stack    W-09 Stack    20 h ago     38 GB   38 GB

The main checkout                        main          7 h ago      33 GB   22 GB
```

- **In use:** an open piece or wave has it, or an agent, a job or a Claude session
  works in it.
- **Has work that is only there:** files that are not committed, or commits that
  are in no other branch the project knows as landed. This says which.
- **Free:** its work landed, or its commits are all in the main branch, and nothing
  is uncommitted. "Free" and not "left over": a coordinator may use it again for the
  next piece, as happens today.
- A folder that is gone while git still lists it is named as such.
- Where foreman cannot tell, it says so and why, and never "free".
- Enter opens one: its pieces, its uncommitted files, and each build folder with its
  size. `o` opens the folder in the editor.

**What building it showed.** The second group is called "Has work that has not landed", since commits stay on their
branch when a worktree goes. A bisect, merge or rebase that is under way counts as work too, and a worktree that git was
told to lock as in use. macOS says that far more is free than nothing uses, as it can clear some when it is
needed: the page gives both numbers.

## When it is measured

Only when the person opens the page or presses `r`, or when an agent asks. Never by
itself and not in the background.

- What git says takes a moment and is there at once. The sizes come one by one as
  they are counted; in the example each worktree took 2 to 7 seconds.
- The sizes are kept with the time, so opening the page again shows the last ones at
  once and how old they are. `r` counts anew.
- Leaving the page ends the counting.

A size is what the disk counts for the files. On a Mac copies may share their space;
deleting one then frees less than the page says, and the page says so.

**What counts as a build folder:** one that git ignores and that a build tool made:
Cargo's by the mark it puts there, Gradle's beside a Gradle build, `node_modules`,
Python's virtual environments. Others can be named in the settings:

```toml
[worktrees]
build_folders = ["out", "dist"]     # besides those foreman knows
```

## What an agent gets

It is never sent. It can ask with the tool it has: `state` with `only: "worktrees"`.

```
worktrees  6, 293 GB, of it 292 GB build · disk 173 GB free · sizes 2 min old
in use     harbor-app-search  fix/index-order  W-11  77 GB
has work   harbor-app-emoji  feat/emoji  11 files not committed
free       harbor-app-wave 78 GB · harbor-app-docs 56 GB
           harbor-app-keys 44 GB · harbor-app-html 38 GB
```

- Only of its own project. At most 20 worktrees by name, then a count.
- With sizes that were counted in the last 10 minutes it gets those. Otherwise it is
  told that they are old or missing, and can ask with `measure: true`.
- No new tool and no line on the state page, so it costs nothing until it is asked.

## Deleting: a second step

First the page only shows. Deleting is built after it, once the person has seen
that the page judges right. It is for the person alone; an agent cannot do it.

- `d` on a free worktree deletes **its build folders**, after a `y` that names them
  and their size. The worktree and its branch stay, and the next build makes them
  anew. This is what gives back nearly all the space.
- `D` on a free worktree removes **the worktree**, by git's own command without
  force, so git refuses where something would be lost. The branch stays.
- Neither is offered for one that is in use or has work that is only there, nor for the
  main checkout. All of it is looked at again right before deleting.

**What building it showed.** `git worktree remove` without force refuses for files that are not committed, but it deletes
what git ignores without a word: a `.env`, data, even a whole repository in an ignored folder. So the question names
those, and a repository or another worktree within has it refused. The same goes for a commit that no branch has, which can be where
the work landed by a squash. Programs that are at work in the folder are named and do not stop it, since an idle
shell would; one that comes after the question does.

## Ways to do it

1. **A page that counts when asked** (recommended). Costs nothing otherwise. The
   first look takes up to about half a minute for many large worktrees.
2. Count now and then in the background. The numbers would always be there, but it
   reads millions of files while builds run, which the person ruled out.
3. Only a command that prints the list. Small and good for an agent, but the person
   would have to know of it, and could not go on from a line.

## Not in it

- Separate clones of the project: git does not connect them, so foreman does not know
  them. In the example there was one more, of 58 GB.
- All projects at once. `P` changes the project, as on every page.
- Merging, rebasing or cleaning up branches.
- Limits on how much worktrees may use, and warnings.

## How it is checked

- Made-up repositories: landed by merge and by squash, uncommitted files, commits
  that are nowhere else, a detached one, a folder that is gone, one in use by a
  session only.
- That a folder named `target` or `build` which git knows, or no tool marked, is not
  counted as a build folder.
- That nothing is counted while the page is closed, and that leaving it ends it.
- For deleting: that each case that is not free is refused, also when it changed
  between the question and the `y`.
