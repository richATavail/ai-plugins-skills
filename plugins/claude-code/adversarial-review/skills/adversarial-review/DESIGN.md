# /adversarial-review — design

Status: describes the plugin as it is built, except where a section says otherwise.

## 1. Purpose

Green gates prove that what was checked still passes. They do not prove
that the right things were checked. An adversarial review is a second
reader with no stake in the implementation: it receives the change, the
documents that govern it, and optionally a statement of the goal, and
tries to show where the code and those disagree.

It also reviews code that has not changed: a person can point it at files and
folders and have them read as they stand (§5.6).

The tool is self-contained. A person can run it on code they wrote
themselves, with no orchestrating agent, no tracker, and no session
history. Nothing in it assumes any of those exist.

It is not a replacement for `/code-review`. That command looks for bugs in
a diff. This one checks a change against what governs it, records findings
that outlive the session, and tracks them to resolution.

## 2. Invocation

```
/adversarial-review [--branch [<base>] | --uncommitted | (--staged | --commit <commit> | --tree <tree> | --patch <file>) [--base <base>] | --path <path>... [--exclude <path>]...] [deep] [--profile <name>] [--since <run>] [--second <profile>] [--build <command> [--program <path>] | --program <path> --built-from <commit> | --no-program] [--no-wovenspec] [--goal "<text>" | --goal-from <id>]
/adversarial-review-resolve [<run-dir> | <report.html> | <findings.jsonl>]
/adversarial-review-resolve --list | --list-resolved | --list-pending
```

| Argument | Effect |
|---|---|
| none | One reviewer agent, one pass. |
| `--branch [<base>]` | Review all since the branch left its base, or `<base>`, without asking for a scope. |
| `--uncommitted` | The same for what is not committed. |
| `--since <run>` | A second look at what changed since a run of an exact state (§5.9). |
| `--second <profile>` | A second reviewer of the same exact state, blind to the first (§5.11). |
| `--build <command>`, `--program <path>`, `--built-from <commit>`, `--no-program` | A program the reviewer may run, for an exact state (§5.8). |
| `--staged`, `--commit <commit>`, `--tree <tree>`, `--patch <file>` | Review an exact state from a copy, against `--base <base>` or what is usual for it (§5.7). |
| `--path <path>` | Review a file or folder as it stands, with no diff (§5.6). Repeatable. |
| `--exclude <path>` | Leave a file or folder out of what `--path` picks. Repeatable. |
| `deep` | A workflow: parallel reviewers, one per dimension, and an independent verifier per finding. Costs several times more. |
| `--profile <name>` | Use a set of choices from the settings (§4.2), and ask for none that it sets. |
| `--no-wovenspec` | Skip wovenspec detection and run the generic review. |
| `--goal "<text>"` | The task statement (§5.1), passed through verbatim. |
| `--goal-from <id>` | Take the statement from a tracker entry's description, verbatim. Only in a repository that has a tracker. |

The two review axes are independent. Whether a goal is given decides what
the review is *about* (§5.1); `deep` decides how much machinery runs.
There is no `wovenspec` flag: the skill detects it (§3).

Every question in §4 is skipped when an argument already answers it.

## 3. Wovenspec detection

The wovenspec variant runs only when both hold:

1. `wovenspec.toml` exists at the repository root.
2. The `wovenspec_*` MCP tools are connected in this session.

If the file exists but the tools are absent, the skill says so in one line
and runs the generic variant. It never falls silently into the weaker
review, because a reader would take the report to be a spec-governed one.

The report header names the variant that ran.

## 4. Configuration questions

Asked with `AskUserQuestion`, which allows four questions per call and two
to four options per question. Deep mode has five, and takes a second call.

1. **Scope.** Options are built from the detected stack: the whole branch
   against the default branch; uncommitted changes only; a unit chosen
   from the changed ones (Cargo crate, Gradle or Maven module, package
   directory, Python package); or existing code at a path (§5.6). The
   question holds four options, so only the most-changed unit is listed, and
   "Other" takes the path of another.
2. **Goal.** "None (blind review)", or "Other" for the statement typed
   in. Skipped when `--goal` or `--goal-from` is given.
3. **Reviewer model.** Choices come from `config.toml` (§9), not from the
   skill text, so a new model is a one-line edit. The Agent tool accepts
   `sonnet`, `opus`, `haiku` and `fable`; `config.toml` maps a label to one
   of those values and marks a default per mode.
4. **Effort**, right after the model. An effort is called what Claude calls it, `low`,
   `medium`, `high`, `xhigh` or `max`, here and everywhere: a second set of names would
   have to be translated. Until 0.10.0 a reviewer ran at whatever its chat ran at, and
   nothing said so.
5. **Verifier model** (`deep` only). The verifier checks a finding against
   the tree, which is cheaper than finding it. Its effort is not asked for: it is
   `defaults.verifier_effort`.

The shipped reviewer is Opus at high effort. In a blind comparison on five pieces of one
Rust repository (2026-12) it found three serious defects and cost less, while Fable at medium found none.
The two differ in effort as well as in model, so that is a hint and no proof.

The first version only reports. Fixing findings is the resolve skill's job
(§7); there is no "after the review" question.

### 4.1 Configuration layers

Settings come from these layers, each overriding the one before it
key by key (a layer that omits a key leaves the earlier value in place):

1. `config.toml` beside `SKILL.md`: the defaults the plugin ships. It is
   read, never edited by the person: a plugin install is a cached copy
   that each update replaces, so an edit there would be lost.
2. `~/.claude/adversarial-review.toml`: the person's own defaults, for
   every repository. It lives outside the plugin so it survives updates.
3. `<repo>/.claude/adversarial-review.toml`: project defaults, which may be
   committed so a team shares them.
4. In a linked worktree, `.claude/adversarial-review.local.toml` of the main
   checkout: git does not carry that file along, and it was missing there without a word.
5. `<repo>/.claude/adversarial-review.local.toml`: personal overrides for
   one checkout, never committed.
6. Command-line arguments.

Personal goes over shared, and near over far. The main checkout's shared file does not count in a worktree, which has that in the
version it is at. Its personal one gives no more leave than any file in a project (§4.3), and paths in it start from the worktree. `settings` names the files that
were read (`files`) and, for each value that is no shipped default, the one with the last word (`from`).
A review that a session starts takes model and effort from the person's own file alone, whatever `from` names (§4.3).

The project layers may set: the default scope; the default reviewer and
verifier models; the `deep` dimension list, cap and verifier batching; the
paths the review ignores (generated code, vendored code); extra governing
documents the reviewer must read; and `no_wovenspec` for a repository that
has `wovenspec.toml` but should not use it.

A configured default is offered first in its question. `ask = false` skips
the question and uses the default, so a project can make the command
prompt-free.

The files hold values from a fixed schema and nothing executable. An
unknown key is reported and ignored, not guessed at. Because a project file
arrives with the repository, it cannot hide cost: the number of agents, their model and
their effort are stated at each start whatever the file says, and for a start by a
session such a file sets none of them (§4.3).

The program reads the files, and the skill asks it (`review_run` `settings`): merged by one
rule, with a wrong value refused by its file and key. What only a profile names and is not there
is told, and refused when that profile is asked for: another project may have it. A model whose
name stands for another is told with both, as `opus (fable)`.

The skill adds `adversarial-review.local.toml` to `.git/info/exclude`
alongside the output directory (§6).

### 4.2 Profiles and checklists

A profile is a name for choices made together often: `model`, `effort`, `checklist` and
`documents`. What it leaves out comes from `[defaults]`. Its name says what is reviewed, or
how. None is shipped that would only be another word for an effort.

A checklist is what the reviewer works through: `code` or `plan`, which the brief brings, or
one of the person's or project's own (`[checklists.<name>]`). **`plan`** is for a text that
people or agents will follow: what it assumes and does not show, missing cases,
contradictions, what cannot be undone later, and steps two people would build differently. It is refused for a
change, which would then be reviewed without the checks for code. With `deep` its lines are the dimensions. A
mistake found there costs the least. A profile of the same name is shipped, for `--path`.

### 4.3 A session that starts a review by itself

A session that coordinates other agents' work may want a finished piece reviewed. The command
is for a person and asks questions, so there is a tool, `review_start`, that takes
every choice in one call. It makes the run and the whole brief, and answers with the agents to
launch: model, effort and prompt, what that comes to, and what to do afterward. The session launches
them; the plugin starts no agent, and no hook or timer calls the tool.

- **It needs the person's leave**, off until given, in `[agents]` of their own settings file: for
  every project, or for some with all their worktrees. `may_start = false` switches it off,
  whatever is named. A project's files come with a clone, so
  there the table is ignored, and said to be. Models and efforts beyond the default ones have to be
  written down there too.
- For such a start, model and effort come from the shipped file and the person's own alone. The
  checklist and the documents may come from the project.
- An agent of the session is refused, so that no review starts another.
- No `deep`: it costs several times more, and the Workflow tool asks for a person's word.
- **It is a permission and no lock.** A session can launch an agent of its own without this
  plugin, and could call `review_run` `start`. That is not tied to a typed command, since a chat
  that was resumed would then be refused wrongly.
- Not a skill: its line would stand in everybody's sessions for something most never allow.
  The person says in the project's instructions when a review is wanted; the README has the words.

## 5. The review

### 5.1 Independence, and what a goal is

The reviewer reads the whole tree, with the diff as its focus. A reviewer
limited to the diff reviews like someone unfamiliar with the project: it
finds surface problems and cannot find a defect that depends on how the
rest of the code behaves.

The brief names the command that produces the diff, the governing
documents, the optional goal, and the output contract; the reviewer runs
the command itself, so a large diff never passes through the coordinator.
The program writes the brief from `reviewer-brief.md`, so no agent words it (§9.1).
It never contains the implementer's reasoning,
the conversation, or any claim that the change works. A reviewer told
that the change works confirms it.

The goal is the line between the two:

- A **goal** states what must be true, as a requirement: "importing a file
  with duplicate IDs must be rejected." It lets the reviewer test the
  implied edge cases, which is where the deeper defects are.
- A **claim** states what the implementer did or believes: "duplicate
  handling now uses a set check and works." It is excluded.

**Places to look at** (`look_at`) are a third thing. Whoever wrote a change knows where it is delicate, but "the writer finds these four functions weakest" is
the writer's reasoning, and in a brief it steers. So a reviewer gets them with the answer to its first conclusion, looks, and may conclude again. The run
keeps both conclusions and which findings came after, so that it shows whether asking was worth it. Until the review is over they are
kept outside of the run's folder, where the reviewer reads (§6), and neither brief nor prompt says that something is to come. Each of several reviewers gets them once.

The goal is passed through verbatim. The skill never paraphrases or
summarizes it, because a paraphrase carries the paraphraser's reasoning.

**With a goal**, the review checks the change against the goal as well as
the governing documents, and the report is marked *goal-checked*.

**Without a goal**, the review is blind: a code-quality review of whatever
the scope contains, against the governing documents if the repository
has them. The report is marked *blind*. Because it needs no context, it
suits code the person wrote directly.

### 5.2 What the reviewer checks

Generic variant: the diff against commit messages, any plan or design
document the repository keeps, the repository's own `CLAUDE.md`, and the
tests that changed alongside it. Dimensions: spec or plan drift, missing
or weak tests, edge cases and error paths, public-interface changes, and
concurrency or ordering where the code has any. A repository with no
governing documents gets only the dimensions that need none, and the
report says which were skipped.

Wovenspec variant adds, through the MCP (never by grepping `specs/`):

- `wovenspec_start_here` first, for the addressing line and freshness.
- For each changed annotated item, `wovenspec_bridge_for_section` on its
  claimed coordinate, and whether the spec text still describes what the
  code now does.
- `wovenspec_citation_check` on every coordinate the diff adds or edits.
- Changed items with no claim, through `wovenspec_features_unclaimed`.
- `wovenspec validate --working-tree` for the exact drift list.

An empty bridge result is not a finding; the reviewer walks subsections
before concluding anything, as the repository's `CLAUDE.md` requires.

### 5.3 A clean review must show its work

"No findings" from a reviewer that did not look is indistinguishable from
"no findings" from one that did. The report lists every check run and what
it covered even when the findings list is empty. Each check is appended to
`checks.jsonl` as it is run, for the same reason findings are appended
as they are confirmed.

**What was not checked** is its counterpart, in `not_checked.jsonl`: one `{what, kind,
why}` a gap, the kind being `left_out`, `could_not_run` or `taken_on_trust`. It tells a
person where to look themselves. The brief asks for gaps that could hide a defect, and the
program demands none, since a reviewer that must name one invents it. Gaps alone do not make
a run complete: they do not show that anybody looked.

Each gap is known by its place, `N1` and so on: lines are only ever added, so older runs have IDs too. `set` with `gaps` records what somebody did about one, in
`followed_up.jsonl`, the last word counting. It has no status, since a gap is followed up or is not. `close` names those that are not, and does not refuse: a gap is a hint
and not a debt. What a reviewer that failed was to look at has no ID; that is to be reviewed.

**The conclusion** says whether what was reviewed can go in: `ready`, `ready_after` with the
findings to be dealt with first, or `not_yet`, and why. It is not called a verdict, which a
finding has already (§5.4). Each reviewer gives one, last, in `conclusions.jsonl`; a later one takes the place of an
earlier, since a finding may come after it.

- For the run the strictest counts, with the findings that all of them name. A `high`
  finding nobody named is added, unless it is `invalid`. Where a reviewer failed or gave
  none, there is none for the whole: what nobody judged is not ready.
- A lone reviewer is refused `ready` beside a `high` finding. One of several is not, as it
  cannot know what the others found; the rule for the run covers that.
- It is not rewritten once findings are settled. Each finding it names is shown with where
  it stands: "ready after F1 (fixed), F3 (open)", or `missing` if its line is gone.
- Nothing acts on it. It is one reader's opinion, for whoever decides.
- What is older than the change (§5.4) counts for none of this. A finding that a reviewer named and then corrects to be older stays named until it concludes again, which the answer to the correction says.
- **The counts come from the tool**, with the answer to a conclusion: one reviewer had counted by hand, and wrong.

The program (`conclusion.rs`) and the pane (`summary.ts`) each put it together, and both are
held to the cases in `contract/adversarial-review/conclusions.json`.

### 5.4 Finding record

One JSON object per line in `findings.jsonl`, appended as each finding is
confirmed, not at the end, so a reviewer that dies mid-run leaves a usable
file.

| Field | Meaning |
|---|---|
| `id` | Run-unique, stable. |
| `severity` | `high`, `medium`, `low`. |
| `dimension` | Which check produced it. |
| `file`, `line` | Anchor. Line anchors rot, so the resolve skill re-verifies them (§7). |
| `summary` | One sentence naming the defect. |
| `failure_scenario` | One concrete case in two to four sentences: the input or state, the path through the code, the wrong result. |
| `evidence` | Optional. What the reviewer ran or read to confirm it, and what it saw. |
| `also_at` | Optional list of other places with the same defect, `file:line - note` each. |
| `verdict` | `confirmed` or `plausible`. Set by a verifier in `deep`; in base mode the reviewer sets it and states what it checked against the tree. |
| `status` | `open`, `fixed`, `invalid`, `deferred`. |
| `resolution` | Free text, filled when status leaves `open`. |
| `own_severity` | Optional. How severe whoever acted on it holds it to be. The reviewer's stays, and counts, order and filters go by that. |
| `settled_command`, `settled_showed` | Optional, together. What was run to see what became of it, and what that showed. A new resolution without them, or opening the finding again, takes them away. |
| `older` | Optional. True for a `high` or `medium` defect that was there before the change and has nothing to do with it. |
| `was` | What the finding was before its reviewer corrected it, the oldest first. |
| `verified` | Set when a verifier's verdict is applied (`deep`). |

**Corrections.** `review_note` takes `replaces` with a finding: it takes the place of the one with its ID, which is kept in `was`. Without it a taken ID is refused, as a slip would
wipe out another finding. It is allowed until the review is over, since places to look at come after a first conclusion, and refused once somebody settled the finding. What
a verifier said of the old wording is not kept as said of the new. With several reviewers an ID that does not begin with a reviewer's name is refused, so that a slip does not hit another's finding; which of them sends a note nobody can tell.

**Older defects** are recorded for every review of a change, and for none of existing code. They are listed apart, count for neither numbers nor conclusion, and may not be named in `after`: whoever reads the
review decides on the change by it. The reviewer is not to look for them, and leaves out a lesser one. They have to be settled before closing, or they would be lost. A second look does not hand them
over. Programs before 0.19.0 count them as the change's, which is stricter than need be.

### 5.5 Modes

**Base.** One agent, the §5.1 brief, findings appended as it goes.

**Deep.** A `Workflow` run. One reviewer per dimension in parallel; each
finding then goes to a verifier agent that tries to refute it against the
current tree. Findings a verifier refutes are recorded with
`status: invalid` and kept in the report under a collapsed section, so a
reader can see what was discarded and why.

`config.toml` sets the dimension cap and whether verifiers run one per
finding (the default) or in batches of a stated size. The workflow size
guideline in this setup is "under ten agents" and is not a hard limit; the
run states its agent count before it starts.

The workflow cannot write files, so it returns the verdicts and the
coordinator applies them in one call of `review_run`; no two agents ever
rewrite `findings.jsonl`. Reviewers number findings per dimension (`D2-F1`)
so their notes in the shared file cannot collide, and the program refuses an ID
that is taken. A dimension whose
reviewer did not return, and a finding no verifier answered, are named to
the user as unreviewed or unchecked, never treated as clean. The run keeps both, and its
report shows them: who reviewed which dimension of a change is in `dimension_reviewers`,
a key of its own because each of `reviewers` has a list of files, without which an older
copy of the program refuses the run. Applying a verdict marks its finding `verified`, and
one without the mark is shown as not verified. No list is passed at the end: it would miss what a reviewer
recorded before it failed, and go stale when a verdict comes later.

A verifier reports whether it located the code a finding cites. One that
did not has checked nothing, so its answer is never applied: the finding
is listed as unverified, not refuted. Agents may run in a directory other
than the repository, so every agent is given the repository root and told to
use absolute paths.

Invoking `deep` is the opt-in the Workflow tool requires.

### 5.6 Reviewing existing code

With `--path`, the target is chosen files and folders as they are on disk,
uncommitted edits included. The coordinator's steps are in `path-review.md`,
which replaces some of `SKILL.md`'s and is read only for such a review.

**Same machinery, its own words.** The run, report, pane and resolve steps are
those of a diff review. The brief shares its reporting rules, and has a second
wording for the passages that speak of a change. Diffing against an empty tree
would need no second wording, but would present old code as new, and the
reviewer would judge it as that.

**The root** is the widest folder reviewers may read, and holds the run. It is
the git repository that contains every pick; else the session's directory, if it
contains them; else the deepest folder that does. A target outside the
session's directory is therefore not visible in the pane, and the skill says so.
Git is not needed: without a repository a run id ends in `nogit` and
`base_commit` is empty.

**What is in scope** is decided by the program (§9.1), not by the coordinator's
own search, so it does not depend on the platform's tools and is the same each
time. The decision nearest to a file wins, so a file can be picked from an
excluded folder. In a repository, files git ignores are out unless picked. The
program names what it could not include: binaries, links that lead outside the
root, hidden folders where there is no git to judge them, submodules and the
like. The report lists these too.

**What git ignores** is skipped by design, but said: otherwise "12 of 12 files
read" could be taken to cover it. The confirmation and the report's Coverage
section give a count and names. A whole ignored folder is one entry, so
`node_modules` is one line and is not walked. The entries have a file of their
own, because a long list among the paths that could not be read would bury them.
A run recorded before that file existed says nothing about ignored files.

**Dependencies and build output** are left out on purpose. The program flags
folders by name (`[path].build_folders`) and the manifest beside them, but does
not drop them, because `build` or `target` can hold source. The coordinator
decides on each, asks when it cannot tell, and records the reason. It cannot
overrule the person: a folder they picked is reviewed.

**How many reviewers** is the coordinator's judgment from file and line counts,
since a folder, unlike a diff, has no natural size. It never opens the code to
decide, which keeps it independent. Files are divided among parts `P1`, `P2` and
so on, and the program refuses a division that drops a file or gives it to two
parts. With `deep`, every part gets a reviewer per dimension.

**Staying on target.** Reviewers read anything under the root, but report only
defects in the target or in how it and other code work together. In a divided
review a defect belongs to the part whose file has to change, so that it is
reported once.

**Confirmation.** The person sees the picks, the exclusions with their reasons,
the size and the reviewers, and starts, changes or cancels. Nothing is created
before that. `ask = false` states the same facts and goes on. The program begins
the run only if the files are the ones that were confirmed.

**Coverage** answers for a folder what §5.3 answers for a check: whether it was
looked at. Reviewers record each file they have read in full. The report
compares that with every file in scope and names the rest, so a reviewer that
dies, or skims, or was never started, shows as a gap. It rests on the reviewer's word, and the
report says so. Records for files outside the reviewer's list count for nothing,
and neither do those of a reviewer that failed.

### 5.7 Reviewing an exact state

`--branch` and `--uncommitted` read the live files, which can change under the reviewer. A state that
is named is read from a copy instead: what is staged, a commit, a tree, or a patch on its base.

- **The base is taken as it stands.** Only a commit that does not descend from its base commit is
  measured from where the two parted: work done on the base since would else show as undone.
- **A stack of patches is a run for each.** A start answers with the `tree` it reviews, which is the
  `base` of the next one.
- **The copy** is made with git's own index commands on an index of its own, so that the person's
  index, files and hooks are left alone. It has all that git tracks in that state, and
  is no repository. The reviewer may build and test in it. Its files are written by the
  `.gitattributes` of that state. Where the disk takes two names for one, the start and the brief say so.
- **Where:** `~/.cache/adversarial-review/<time>-<number>/`, for the person's eyes alone. Inside
  the project, build tools find the project's own files above it, and Cargo refuses. Under
  `.claude`, Claude Code refuses to write. The person allows the folder once
  in Claude Code's settings (`permissions.additionalDirectories`); the plugin does not allow it itself.
- **Whether that is there is looked for** in the settings files that Claude Code reads: those managed for the computer, the person's (by `CLAUDE_CONFIG_DIR` where that is set), the project's
  two, and the main checkout's local one. `access` of a start and `copies` of `settings` name the file that has it, and whether that counts only for sessions started in that project, or say that it was not found, and point out the setting at the top level of a file, where it does
  nothing. It is never called allowed or not: `--add-dir`, a rule or the session's mode may allow it, and a rule may deny it. So it is only told, and nothing is refused for it. Nothing else in those files is told, and none is written.
- **Build output goes first:** at the finish the program removes from the copy what git ignores there, by the
  `.gitignore` files in it and the person's excludes, asked with an index of its own for each time: two starts at once shared one at first,
  and without an index git takes nothing for tracked. Two copies held 10 GB each for hours, until their findings
  were mended. A tracked file stays, also in an ignored folder; so does what a reviewer wrote and git does not ignore. Folders are
  not known by name, since `build` can hold source. No path is followed through a link. It is done after
  the call and the run's files were checked and before the report is written; cut off, it goes on with the same call, which then tells only what it
  removed itself. A repository that a reviewer made in the copy is not looked into, and its size counts for the copy. A next start does the same for runs that are over and
  not closed, but for one that somebody holds just then, and never for a running one. As git may take a tracked file for another where it is set for
  a disk of another kind (letter case, forms of Unicode), only what it ignores under each such setting goes. Where git cannot say, as without the tree, nothing is removed, and that is told.
- **When it goes:** when its run is closed or deleted, when the start fails, and at the next such start
  if its run is gone. Beside each copy lies the program's mark, a file that names the run. A copy is found
  by its mark alone and never by what `run.json` says, since that file may come from
  anybody, and only what has a mark is ever removed.
- **What the run keeps:** `exact` in `run.json` (the kind and the name given, full ids of base and tree,
  whether the worktree's index held the tree) and `change.patch`, since git clears away
  trees that nothing refers to.
- **What is reported** is what the change brings in, makes worse or fails to mend. An older defect is
  left out, since an open high finding would hold the change up; a serious one is named in the
  conclusion's reason.
- **Moved on:** where the index held the tree at the start, it is compared at the end, and a
  difference is said above the conclusion. Committing what was staged is none.
- **The wovenspec variant** only where the worktree holds the state with no tracked file changed
  since: its tools speak of the live files.

### 5.8 A program to run

The best findings came from reviewers who ran the program on small projects of their own. For an exact state a start
can give `program`, and the brief then has a section on it.

- **`build`**, a command for the copy's top folder, is what is meant to be used: what is built there can only come from
  the reviewed state. The reviewer runs it, under Claude Code's permissions; the plugin runs nothing.
- **`path`** alone is a program that is there already. It needs `built_from`, whose tree must be the reviewed one.
  This is a statement that nothing can prove, and it is passed on as one. Dates are not compared: they do not
  show what a file was built from. By its size and time it is seen whether it was replaced by the end.
- **`kind`** is `debug` or `release` as stated; without it the reviewer is told that nobody said.
- **Where commands come from:** the call, or `[[programs]]` in the person's own file, by project. A
  project's file sets none, as it may come with a clone (§4.1).
- **One that is set may wait:** with `use = "asked"` it goes into a review only where a start gives `program` with `set`. Else each start that wanted
  none had to say so.
- **Live files have no program:** they change while they are read.
- Trials go in `trials/` in the run's folder, and stay. At the end every file there that is not the run's own is counted,
  and `run.json` keeps `left`. Until 0.18.0 it was counted up to 10,000 files, so an older run may say "more than".

### 5.8.1 Building

A build from nothing in a fresh copy takes so long that reviewers left it out; and at times nothing may build, as while another
session's timing tests run.

- **`[[building]]`** in the person's own file holds `how`, their lines for a project, and `folders` that a build may write to besides. The brief has both, in
  every kind of review. They are passed on as they are: fields for jobs, variables and caches would need one for each tool. A
  project's file sets none, as with programs.
- **`building: "none"`** at a start: the brief says that nothing is built or run, and leaves out each passage that would allow it, so that it does not say
  both. Everything of that kind is a section `Building:` of `reviewer-brief.md`, in two forms. A program goes not with it.
- **A deep review's verifiers** read no brief, so the workflow passes on what holds for building. With `none` they leave a finding that only a run could settle
  out of their verdicts, so that it counts as not verified and not as refuted.
- **It is said and not enforced**, as all of the brief is. `run.json` keeps `building`, and the report says where nothing was to be run, since that explains
  a thin list of checks.
- **Silence:** nothing shows of a build, so a reviewer with a copy may be silent for 45 minutes before it counts as gone, and any other, or one that builds
  nothing, for 10. The program (`Facts::quiet`) and the pane (`quietMinutes`) are held to `contract/adversarial-review/quiet.json`.

### 5.9 A second look

`since` names the run of an earlier review of an exact state. The base is then the tree which that one reviewed, unless `base` is given, and all of
§5.7 holds. The reviewer is a fresh one.

- **It gets the earlier findings, and not what became of them.** That one was mended is a claim that the change works
  (§5.1). Those marked invalid are left out, and those older than that review's change, and the start says how many.
- What the earlier review was itself to look at again, and did not find gone, is taken over, its ID with `E-` before it. So nothing is
  lost along a row of looks.
- **`base` has only the mend looked at**, and the earlier findings checked off all the same: a merge in between was once twelve times the size of the
  mend. The brief then says that they were found in another state and may lie outside the change. How much lies between and is not
  looked at, such as how a conflict was resolved, is told at the start, at the end and in the report (`since_gap`). A `base` that is older than the earlier
  state leaves nothing out.
  It is worked out from the states, file by file: a base on another line lacks the reviewed work, which is then looked at once more and is no gap;
  reviewed work that a merge or a revert dropped is one.
  It is said as well where nothing is left to review.
- **Without it a start names every merge** since, with how much it brought, and what to give instead: the last merge as `base`, or
  where nothing came after it the commit before. Nothing tells a merge of the mend's own branch from one of others' work, so both are named. They are looked for on the way back to the commit that holds the earlier state: `exact` keeps
  `head`, the commit a state was made on, and what was staged then may have been committed since. If no commit holds it, as after a rebase, that is said, and so is what cannot be
  known. A merge that is staged and not committed is named whatever the base. Others' work that came as a plain commit, a squashed merge or a cherry-pick looks like any other and is not told apart; the size of the whole change is told for that.
  Merged files are not left out by themselves: a mend may touch them too.
- **After two blind reviews** (§5.11) the findings of both are handed over, the other's with `B-` before the ID, each with an answer of its own. One
  that somebody held to be the same defect says so. What both had taken over is there once. A reviewer's own finding cannot have an ID that begins with `E-` or `B-`. `since_other` in `run.json` names the other.
- A patch is applied to its base as ever, and what comes of it compared with the earlier tree.
- For each it records `rechecked`: `gone`, `still_there` or `cannot_tell`, with why, in `rechecks.jsonl`; the last word
  counts. What is still there it also records as a finding of its own, so that the run is settled by itself.
  `ready` is refused while a high one is not gone, and that one is not, after `ready`.
- One without an answer is told as unanswered. The earlier run is not changed.
- It is refused for a run that is not complete or not of an exact state, whose tree git has removed, and for `deep`:
  one reviewer answers for the list.

### 5.10 The writer's own checks

A session may pass on what the writer ran, as `checks`: the command, whether it passed, what it showed. It is off until the
person's own file has `may_give_checks = true` under `[agents]`. The brief has every command, and of those that failed the end
of what they showed, marked as a statement. That one passed is never said there; the report has all of it.
`writer_checks.jsonl` lies in the run's folder, where a reviewer that goes looking could read it: the brief does not name
it, and that is all that keeps it apart.

### 5.11 Two reviewers, blind to each other

`second`, with a profile, a model, an effort or a goal, has one start make two runs of the same exact state. Each has a folder, a
copy, a report and a conclusion of its own, and once it is over `pair` in `run.json` with the other's name. The briefs are the same but for a goal of the second's own, by the first
one's checklist and documents, and say nothing of it: of a profile the second takes the model and the effort alone. Where its own checklist or documents would have been others, `asked_as` in `run.json` names the first one's profile (empty for none), and the report, the pane and the table by profile say "quick, asked as data". It is for the few changes that can lose data or cannot be taken back: it costs a second review.

- **One state:** both must be of one tree, else both are taken away and the start is refused. So it is for exact states
  only, and not for `deep`. The person's leave is asked for both before anything is made.
- **A goal of its own** for the second: of 17 findings on one large change, reviewed by one model for two goals, only one was the same. With a goal alone the model and
  the effort are the first one's. Where the goals differ the comparison shows both, since what only one found may lie outside of what the other was asked.
- **While a reviewer is at work its run's folder does not name the other.** One read it there. `pair` and `asked_as` lie in `aside-<run id>.json` beside the
  runs, and the finish takes them into `run.json`. To name it in the first run alone would leave the first reviewer to see it.
- **Nothing holds an agent back** from reading what its user can. When one stops, Claude Code tells the plugin where its transcript
  is (`SubagentStop`), and the program looks there for the other run's name. Its form is not gone by, only that text. The comparison
  says whether one came across the other, or that nobody looked. What an agent is asked after its review does not count. Watching each tool call was not chosen: the plugin
  answers for its own five tools and touches no other.
- **`compare`** gives what both found, and in `maybe` those that stand within ten lines of each other. Which are one
  defect says whoever read both, with `same`, which is kept in both runs; the program does not guess. It gives `also_at` of each
  finding, since one review may say there what the other has as a finding of its own.
- **Any two of one state** can be compared, with `with`: the same tree, the same tree to compare with, and the same paths, whatever the model, effort or goal. With `same` they become partners (`joined`),
  and it is said that nobody looked whether one saw the other. A run keeps one partner, so that nothing kept is overwritten; a third one is only told of. Both are held while it is written. A second look is not compared with the review whose findings it was given.
- The report and the terminal view show the comparison in either run, with what became of each finding and what each cost. Each run is
  settled by itself.

## 6. Output

```
.adversarial-review/
  current                    pointer to the active run's directory
  aside-<run-id>.json        while the run is at work, what its reviewer is not to
                             know: §5.11 the other of two, §5.1 `look_at`; the
                             finish takes both into run.json
  <run-id>/
    run.json                 run id, variant, review kind, mode, scope, base
                             commit, reviewer model and effort, profile,
                             `started_by` (person or session), `agents` (how
                             many), goal source, goal
                             (verbatim, empty when blind), state, and
                             `closed` {at, by, note} once §7.1 closes it; for
                             existing code also `target` ("path"), `paths`,
                             `excluded` [{path, by, reason}] and `reviewers`
                             [{id, files, failed}]; for a deep review of a
                             change `dimension_reviewers` [{id, dimension,
                             failed}], and for any deep one `marks_verified`:
                             a finding a verifier answered has `verified`;
                             for an exact state `exact` (§5.7): {kind, name,
                             base, commit, tree, copy, is_held, paths, and
                             `moved_on`, in words, once it did}; `holds`, what
                             it held on disk at its end: {run, copy, removed},
                             each with files and bytes
    change.patch             exact state only: the change that was reviewed
    earlier.jsonl            §5.9: what an earlier review found
    rechecks.jsonl           §5.9: one {finding, says, why} per answer
    writer_checks.jsonl      §5.10: one {command, passed, output} per check
    costs.jsonl              §6.1: one {agent, role, what: began} per agent, and
                             {agent, role, model, input, cache_write, cache_read,
                             output, ms, at} per turn of it
    findings.jsonl           §5.4
    checks.jsonl             one {name, covered} per check run
    not_checked.jsonl        §5.3: one {what, kind, why} per gap
    followed_up.jsonl        §5.3: one {gap, resolution, command, showed} per word
                             on one; not there before the first
    conclusions.jsonl        §5.3: one {reviewer, says, after, why} each time a
                             reviewer concludes; runs from before 0.10.0 have
                             neither, and nothing is said of them
    brief.md                 the brief all reviewers read
    scope.txt, parts/P1.txt  existing code only: every file, and each part's
    left_out.jsonl           existing code only: {path, reason} for each file or
                             folder that could not be reviewed
    git_ignored.jsonl        existing code only: {path, reason} for each file or
                             whole folder skipped because git ignores it
    coverage.jsonl           existing code only: {reviewer, read: [files]}
    report.html              static report
    lock                     empty; held while something in the run changes, so
                             that two agents do not undo each other
```

`<run-id>` is a UTC timestamp plus the short head commit, or `nocommit` or
`nogit` without one; for an exact state the beginning of its tree's id.

**One place for a repository.** Each worktree keeps its own runs, unless `[runs] place = "main"`:
then every new run goes to the main checkout's `.adversarial-review/`, and outlives its worktree. The key is
read from the person's file and the main checkout's own, so that all worktrees agree. Tools and views
then look in the main checkout and in each worktree, so that what was there before is
found; nothing is moved. `run.json` has `branch`, and `worktree` where the run lies elsewhere.
Files are opened there only if git lists that folder among the repository's worktrees, or, for one that was
moved by hand, its own `.git` file leads to this repository, since `run.json` may come
from anybody. Else the worktree counts as gone: code is that of the copy that was reviewed, while there is
one, and the main checkout stands in for the rest, which is said. This goes by the run and not by the setting,
which only says where new runs go. A
repository without a main checkout, such as a bare one, keeps to each worktree's own, which is said too.
Several runs may be at work at once: the pane's status line adds them up, each end is told, one that has been
silent for as long as §5.8.1 says no longer counts, as in the terminal view, and a new one takes the pane only from one that is over.

Severity counts are computed from `findings.jsonl` when the report is
rendered, not stored, so a status change can never leave them stale.
`report.html` is self-contained: inline CSS, no scripts from the network,
light and dark themes. It shows the variant and whether the review was
goal-checked or blind, the goal itself when there is one, the conclusion, what
was not checked, severity counts, a
per-dimension breakdown, each finding as an expandable block with its anchor,
failure scenario, verdict and status, and last the checks-run list, where a
long description collapses behind its first words. Findings come before
checks: they are what the reader came for. It is written locally and never
published.

The skill adds `.adversarial-review/` to `.git/info/exclude`, which is
local to the clone and leaves no tracked change to review.

### 6.1 What a review costs

When an agent's turn ends Claude Code tells the plugin the tokens, the model and the time
(`turn.complete`). The plugin knows whose agent it is by its prompt, which names the run, or by a note
it made for the run, and has the program add a line to `costs.jsonl`. Agents' transcripts are not read:
their form is Claude Code's own affair.

- **Tokens are kept, never a price.** Prices are settings with a date (`[[prices]]`), shipped from
  Anthropic's list; the person's own go beside them, and a project's do not count. A review has the price
  of its day. A model that has none is told so and never given that of a similar one.
- **What is not known is said**: "not recorded" for a review without the file, "so far as known" where an agent began
  and did not end, was cut off or is missing, or the review failed, "at least" for a model whose price depends on what a sum does not tell.
- It is a price by the list. What anybody is billed, and what the coordinating session used, is not known here.
- **The table** in the terminal view (`$`) has a row for each model with its effort, and for each profile. A
  finding is *real* once it was fixed or put off and *false* when it is invalid; an open one is
  neither.

## 7. Resolution and cleanup

Reports accumulate, so a report that is finished with has to be removable
without anyone wondering whether something in it still mattered.

### 7.1 Resolving

`/adversarial-review-resolve` takes a run directory, a `report.html` path,
or a `findings.jsonl` path, and resolves any of them to the run directory.
It reads `findings.jsonl` and `run.json`, never the HTML, which is only a
rendering. With no argument it takes the latest run with open findings, and
asks when several qualify.

1. Lists the open findings of the run.
2. Re-verifies each against the current tree before acting on it, using
   the base commit in `run.json`, since an anchor may have moved or the
   code may have changed since.
3. Walks the findings with the user: fix, mark `invalid` with a reason,
   or `deferred`. A deferred finding that is out of scope for the current
   work gets an offer to create a tracker entry, in repositories that use
   one.
4. Updates `status` and `resolution`, regenerates `report.html`.
5. When no finding is `open`, **closes** the run (`review_run` `close`), then
   offers to delete it. Deleting needs explicit approval, per the standing
   rule on deleting files.

A run with any `open` finding is never offered for deletion.

### 7.1.1 Closing

Resolution is not only done in the resolve skill: an agent that fixes the
code in an ordinary session is the common case, and if recording that were
left to the resolve skill it would not happen, and runs would stay pending
for good. So the review's final report ends with the exact tool calls that
record each finding and close the run, and any agent acting on the findings
makes them.

A run is **closed** when every finding has been resolved individually: fixed
(the code now handles it) or invalid (its premise is wrong, with the
reason). `deferred` counts only when its resolution says where it went (a
tracker id or a written reason), so it cannot be a silent way to leave
something. There is no bulk "mark everything fixed": `set` takes several
ids in one call only with a resolution, and the whole call applies or none
of it does. It may add the person's or agent's own severity, also to a finding that stays
open, and what was run to see it (§5.4). `close` refuses while the reviewer is running, while any finding
is `open`, and while a deferred finding has no resolution. It writes
`closed` {at, by (agent or person), note} into `run.json`; `reopen` removes
it, and a closed run's findings cannot change until it is reopened.
Closing never deletes anything.

### 7.2 Listing

A run is **pending** when at least one finding is `open` (or its reviewer is
running), **resolved** when none is, and **closed** once §7.1.1 has marked
it. Closed runs are listed last. A resolved run can still hold `deferred` findings, so the
listing shows the deferred count beside the status.

| Flag | Shows |
|---|---|
| `--list` | Every run on disk: id, age, status (`resolved` or `pending`), counts by finding status. |
| `--list-pending` | Only runs with open findings. |
| `--list-resolved` | Only runs with none that are not yet closed: they need `close`. |
| `--list-closed` | Only closed runs, which are the ones ready to delete. |

Giving a run to any of these lists its findings instead of its row.

### 7.3 Retention

Nothing is deleted unprompted, and only a closed run can be deleted
(the program refuses any other, and any folder that is not directly inside
`.adversarial-review/`). Deleting is a tool of its own, `review_delete`, so that a
person can allow the other tools and still be asked for this one. A deletion is
always the user's choice, made in one of three places, which all end in the same
job of the program:

- the resolve skill, after closing;
- the start of the next `/adversarial-review`, which lists the closed runs
  (id, age, goal or scope, counts) and asks which to delete, none being an
  allowed answer; pending runs older than `[cleanup].stale_days` are named
  as a reminder but are never offered for deletion;
- the pane's `x` key on a closed run, after a y/n confirm.

There is no timer and no age limit that removes anything.

## 8. Terminal pane (last deliverable)

The pane ships in the same plugin as the skills and reads the files the
skill already writes. It opens only on `/review-pane`, so a review never
needs it; installed together, the two cannot drift apart in version.
It reads, and does two things more: it deletes a closed run on a confirm
(§7.3), and it starts a review (§8.1). It never marks anything closed; that is
§7.1.1.

What it shows while a run is active:

- Status line: `review: 3H 5M 2L · running`, cleared when the run ends, with
  a toast stating the final counts.
- A pane, opened by the `/review-pane` command (so it seats at any terminal
  width), drawn from `findings.jsonl` and `run.json`: severity counts, the
  run's kind and state, once it is over the conclusion, how much was not checked,
  and the finding list.
- Selecting a finding (a button per row) shows its summary, anchor,
  verdict, status, the code around the cited line (read from the working
  tree, line numbers from the file, the cited line marked `▸`) and then the
  failure scenario, with dividers between sections. From 90 columns
  of body width the list and detail sit side by side; narrower, stacked.
- Keys, shown in the pane as `n: next` and so on: `n`/`p` step through the
  findings, `h`/`m`/`l` show only that severity (again to clear), `o` opens
  the file at the line in an editor, `c` shows why the reviewer concluded what it
  did and what was not checked, `r` lists past runs (`0` is the latest,
  `1`-`8` pin one; each row gives date, standing and goal), and `x` deletes
  the viewed run when it is closed (a confirm names the run; `y` deletes,
  `x` cancels). The pane refuses an id that is not a strict run id, and the
  program reads the run once more, refuses one that is not closed, removes only
  `<repo>/.adversarial-review/<run id>`, and clears `current` if it named it.
- The program finds the editor and opens the file. The person's own file (§4.1)
  may name any program as `[pane].editor`. The project's files, which may be
  another person's, only choose among the editors the program knows, by name:
  otherwise a cloned repository could have its own code run on a key press. With
  none set it is Zed, IntelliJ IDEA or VS Code, where each system installs them.
  A bare `zed` on PATH is used on a Mac or Linux only when it is asked for: it may
  be OpenZFS's daemon. On Windows no `.cmd` or `.bat` file is started, since its
  shell could run part of a file's name.
- A finding's path is the reviewer's text, so it must resolve inside the
  repository root or it is neither read nor opened.
- Resolving findings from the pane is not built; it waits for the resolve
  skill to be used.

Mechanism, from the plugin API: `$.command.register` for the command, a
`ui.render` hook on `Pane`, and a `$.clock.every` timer started at
`session.start` that re-reads the files with `$.fs.read` every two seconds
and updates atoms. The timer looks for `.adversarial-review/current` in the
session's directory and each parent, so a session started in a
subdirectory still finds it. Without that file the timer clears the status
line and does nothing else, so the plugin is inert in other projects. A
tick that fails (a file caught mid-write) is retried by the next. Parsing
drops a half-written last line, one with no newline after it, as the report
renderer does. At any other bad line the renderer stops with an error, and the
pane shows the rest and says how many findings it could not read; refuted (`invalid`) findings stay out of every count.

The pure parsing and counting live in `hooks/summary.ts`, which the plugin's
tests exercise; `hooks/register.tsx` holds the engine wiring.

Not confirmed by tests, only by use in a live session:

- Whether the timer keeps firing while a workflow is in flight.
- How the pane draws and responds at different widths, and whether the
  finding buttons behave as the API documents.

### 8.1 Starting a review

The pane offers a new review whenever none is running: as its opening screen
where there are no runs, else on `w`. One choice runs the command as it is, for
a review of a change. The other opens the project's tree, to pick and exclude
files and folders (§5.6).

**The pane only builds a command that could have been typed.** It decides
nothing about the review. Start runs that command, and the conversation asks what
is left and confirms, so what was picked is seen a second time with its size
before anything runs. Edit puts the same command in the prompt box, for adding a
goal; it never writes over a draft.

**A row that says picked is reviewed.** The marks follow the command's rule, the
nearest one deciding, and every row shows the mark in force. A folder's pick does
not show on what it does not settle: files git ignores, likely dependencies
(which the coordinator judges), repositories of their own, and hidden folders
where there is no git. Each can be picked itself, and every pick is sent, even
inside a picked folder. Links the review does not follow cannot be marked. The
one thing the tree does not show is `[ignore].paths`, which the confirmation
does.

**The newest run decides what is offered**, not the one on screen, so looking
back at an old run is no way to start a second review over one in progress. A
review that starts takes the pane from these screens, and the marks are kept
unless it is the one they were for.

**The selection is kept** until a review of existing code newer than it appears,
so "Change the selection" returns to it. It lives in the session and is not
written to disk: a saved one could be sent later by mistake.

Names are quoted for a shell. A name with a backtick or a control character is
refused, since skill text can run commands written in backticks. The command is
sent under the skill's full name, `adversarial-review:adversarial-review`, the
one Claude Code lists. A folder shows at most 500 entries and says how many more
there are.

## 9. Files

The plugin, `plugins/claude-code/adversarial-review/` in the repository and
a cached copy of it once installed:

```
.claude-plugin/plugin.json   the plugin's name, version and state contract
skills/adversarial-review/
  SKILL.md                   arguments, detection, questions, orchestration
  DESIGN.md                  this document
  config.toml                shipped defaults (§4.1): models, efforts, profiles;
                             deep: dimension cap, verifier batching
  path-review.md             the steps for existing code (§5.6)
  reviewer-brief.md          the §5.1 brief, and the sections that fill it for a
                             change, for existing code and for wovenspec
  deep-review.workflow.js    the `deep` workflow (§5.5)
  scripts/deep_review_test.mjs  tests the workflow without starting agents
  scripts/words_test.mjs     holds the skills' text to §9.1
skills/adversarial-review-resolve/
  SKILL.md
programs/<system>/           the program (§9.1), one build for each system
hooks/hooks.json
hooks/register.tsx           engine wiring: command, timer, pane, tools
hooks/tools.ts               what Claude reads of the five tools
hooks/program.ts             which build runs here, and running it; tested
hooks/paths.ts               paths as Windows and others write them; tested
hooks/summary.ts             parsing, counting, config file order; tested
hooks/tree.ts                the new-review tree and its command (§8.1); tested
hooks/*.test.ts, register.test.tsx
integration/                 whole reviews through the real program
types/index.d.ts
```

Outside the plugin, and so kept across updates:

```
~/.claude/adversarial-review.toml              personal defaults (optional)
<repo>/.claude/adversarial-review.toml         project defaults (optional)
<repo>/.claude/adversarial-review.local.toml   personal overrides (optional)
<repo>/.adversarial-review/<run id>/           each run (§6)
```

### 9.1 The program, and why Claude has tools

What must be the same each time is done by a program the plugin carries, not by
the coordinator: which files are in scope, what is set, the reviewer's brief, the run's
files, the report, closing and deleting. Its source is `adversarial-review/` at the top of the repository. It
needs nothing installed: until 0.7.1 it was three Python scripts and some lines of
shell, and a computer with Windows often has neither.

Claude reaches it by tools that the plugin registers, and not by commands:

| Tool | Does |
|---|---|
| `review_start` | Starts a review for a session that may (§4.3) |
| `review_target` | Measures what was picked, and checks how it is divided |
| `review_run` | Starts, finishes, lists, finds, settles, closes and reopens runs |
| `review_note` | Adds a reviewer's finding, check, gap, files read or conclusion |
| `review_delete` | Deletes a closed run |

- **Findings hold code, with every kind of quote.** A shell would read them, and
  PowerShell reads them otherwise than a Unix shell. A tool's arguments are JSON.
- **A wrong note is refused at once**, naming the field, while its reviewer can
  still mend it. A bad line used to stop the report at the end.
- **The brief is put together by the program** (`brief.rs`), which carries copies of
  `reviewer-brief.md` and `config.toml`; tests hold them equal. An agent filling it in could let
  slip what it thinks of the code. What comes from outside, such as a goal, is put in as
  it is and never searched for placeholders.
- They wait behind ToolSearch, so that a session without a review does not carry
  them.

`path-review.md` and the skills therefore hold no command with a path in it. What is
left is plain `git` and `bd`, which every shell runs alike.

## 10. Delivery order

1. Base mode, generic variant, blind and goal-checked, report,
   `findings.jsonl`.
2. Wovenspec variant.
3. `/adversarial-review-resolve` with the three listing flags.
4. `deep`.
5. Fixing findings from within the resolve skill. Not built: the resolve
   skill records decisions and does not edit source.
6. Pane plugin.

Each stage is usable on its own. The first two give a reviewer that has not
seen the implementer's reasoning; the third makes reports safe to
accumulate.

## 11. Open questions

1. **Whether the committed project file is wanted.** Some repositories
   gitignore their whole `.claude/` directory; there the project layer is
   effectively personal and the `.local` file is redundant.
2. **Tracker detection for `--goal-from`.** Only a `.beads/` directory is
   recognized; other trackers are not.
3. **Stage 5.** Whether fixing should exist at all, and if so whether it
   belongs in the resolve skill or in a separate step.
4. **Pane behaviors** listed in §8 that only a live session can confirm.
