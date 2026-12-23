# One ledger program: the MCP server first, then the plugin

Status: draft for the person's review, 2026-12-22. It replaces the "MCP server"
section and stage 2 of `2026-12-21-ledger-tickets-and-agents-design.md`, whose
trial results it rests on.

## Intent

The ledger keeps what is waiting on a person working with AI agents. Claude Code
records to it through the plugin, in a terminal, in JetBrains' terminal and in
Zed's Claude agent. Other agents cannot. This gives them the same ledger, so a
person sees one list whichever agent raised an item.

The program that does this becomes the ledger's one set of rules. It is built as
the MCP server first. The Claude Code plugin is moved onto it afterward, and still
installs with one command.

## Goals

- An agent in Zed, a JetBrains IDE or VS Code records decisions and tickets, and
  reads them back, in the ledger the plugin uses.
- An answer the person gives in the pane reaches the agent that asked.
- One program to install, without npm, Node or the `sqlite3` command.
- The Claude Code plugin still installs in one step and needs nothing else, now
  and once it carries the program.
- In the end one copy of the rules, and no more TypeScript than Claude Code
  requires.

## Non-goals

- **Making up for less powerful models.** These are productivity tools that an
  agent will use or won't. Descriptions and refusals are clear, and nothing more
  is done to have a model use them.
- **A view of its own.** What agents record is seen in Claude Code's pane. A
  terminal view comes after this, for people without Claude Code.
- **Supporting Copilot CLI.** It was used for the trial only.
- **Asking trackers.** A ticket shows the status last reported, with its day,
  beads included. The plugin refreshes them when its pane is opened in their
  project, from `bd` and by the person's tracker commands.
- **Capturing beads from a shell.** An agent records them with `record_ticket`.
- **Recording which agent raised an item**, as before.
- **Windows**, in the first release.

## Approaches

1. **One Rust program for both, in two steps** (chosen, D-KPPJ and D-6RXZ). It is
   the MCP server first, which puts nothing in use today at risk, and then the
   plugin's core. The rules exist twice only in between, and the cases that keep
   the two matching then prove the move.
2. **One Rust program for both, at once.** Never two copies, but the first release
   would replace the working core of the plugin as well as add a server.
3. **A Rust server beside the plugin's TypeScript, for good.** Nothing to move, but
   every rule is written, changed and tested twice.
4. **The plugin's TypeScript compiled to one binary.** One copy of the rules, but
   more TypeScript to maintain, which the person does not want.

The first was passed over at the start, in the belief that Claude Code users would
have to install two things. A plugin may carry a program and run it, so they do
not.

Every tool opens the SQLite file directly, through the plugin's store until it
moves and through this program's from then on (D-F3JQ). No background service.

## The program

`ledger-pane`, since `ledger` is an accounting tool's name in Homebrew. It lives
in this repository, in `ledger-pane/`, so that a change to the rules, the server
and the plugin is one commit.

The rules are a library that knows neither MCP nor Claude Code. `ledger-pane mcp`
runs the server over standard input and output and is a thin layer on it, as what
the plugin calls will be. Other subcommands may follow, such as a view.

| Option | Meaning | Default |
|---|---|---|
| `--database` | The ledger's file | `~/.claude/ledger-pane/ledger.db` |

## The tools

The same three as in Claude Code, with the same rules, and two more inputs:

| Input | Tools | Meaning |
|---|---|---|
| `folder` | all | The absolute path of the folder the agent is working in. The project is its repository, a worktree counting as its main checkout, as in the plugin. Outside a repository it is the folder, links resolved, as Claude Code gives its own. A call without one is refused. |
| `session` | all, optional | The ledger session an earlier call of this chat returned |

- `record_decision`: `open`, `edit`, `resolve`, `drop`. A decision is settled
  once; a later attempt is refused with the outcome it has. There is no `project`
  input, since `folder` says it.
- `record_ticket`: as in the plugin. For a bead, the agent's word is kept until
  the plugin next asks `bd`. `gone` is refused, being the plugin's word for a bead
  `bd` did not have.
- `query_ledger`: `kind`, `status`, `limit` and `id` as in the plugin. `scope` is
  `project` unless given; a `topic` named implies its own scope. Only the scope
  `session`, or `topic` without a name, needs a `session`. An empty answer adds
  that the ledger lists only what was recorded in it.

No tool moves, clears or files anything, or reopens a decision.

Descriptions carry all the guidance, since a client may not show a server's
general instructions. They hold no sample ID, since models copied one. A refusal
says what to give instead.

**The project** is found as `hooks/whereabouts.ts` finds it, so that both name the
same one. Where a `.git` is found but `git` cannot be run, or will not tell, the call is refused:
a subfolder would otherwise become a project of its own.

## A chat's ledger session

- Opening a decision, or recording a ticket not yet tracked, without a `session`
  begins one, in Unsorted, named by its date as the plugin's are. The reply gives
  its ID and asks for it in later calls. Nothing else begins one.
- The server links it in `session_links` under `mcp:` and its ID, in the column
  that holds a Claude Code session's ID, and marks its items with the same. So the
  database needs no new column, and it can be told which items were raised through
  the server, wherever the person moves them.
- A `session` given is looked up by that link, never among the ledger sessions.
  The person may have Claude continue an agent's session (`c`), which can fold its
  row into another; the agent goes on with the ID it has.
- One without such a link is refused: there is none, it is another project's, or
  it is only Claude's. An agent sees such IDs in `query_ledger`'s answers. The
  refusal says to leave `session` out to begin one.
- The project, session, link and item are written in one transaction, once the
  input is checked, so a refusal leaves no empty session.
- An agent that leaves it out begins another session. That is visible in the
  pane, and the person can move its items.
- Nothing depends on how many servers a client runs, or on one staying up.

## Answers and changes from the pane

Today an answer pressed in the pane is sent to the Claude session the pane is open
in. For an item raised through the server that would hand Claude another agent's
work, so the plugin changes:

| The person | An item Claude raised | An item raised through the server |
|---|---|---|
| Presses an option | Sent to Claude at once, as now | Logged as the answer, and not sent |
| Presses `Something else…` | Drafted in the prompt box, as now | Written in a field in the pane, and logged |
| Resolves, drops, reopens, promotes, untracks, marks, moves or clears it | Told to this Claude session | Told to the agent that raised it |

What the person does to a topic or a ledger session is told to Claude, as now.

A toast says the agent will see it the next time it uses the ledger, and to send
it a message if it is waiting. The pane and `query_ledger` say `awaiting the agent
that raised it`, so that Claude does not settle it.

Three things the plugin does today would lose an agent its answer, and change:

- **Clearing** deletes an item's events. Before that, each agent whose items go is
  left one event naming them, with any outcome or answer it has not been told. A
  cleared session's link goes too, so the refusal its agent then gets carries what
  was waiting for it.
- **Reopening** leaves an earlier answer standing, so the agent would be told to
  settle again what the person has just reopened. An answer from before a
  reopening no longer counts, as one from before an edit does not. This also puts
  right the pane's `awaiting Claude` on a reopened decision.
- **Pruning** deletes old events. An open decision's latest answer is kept.

The server adds to every reply of a call that gives a `session`:

- each answer to a decision that chat raised and has not settled, every time,
  until it is settled: `Answered in the ledger: D-7KQ2 "Which store?": SQLite.
  Resolve it if this settles it.`
- each other change of the person's to its items, once.

Refusals carry them too. An answer is found by the decision, not by whom it was
told to, so one pressed in an older plugin also reaches the agent.

An idle agent hears nothing until it calls a tool: MCP gives a server no way to
start a turn.

## The database

- The server opens the file for each call and closes it afterward, so an upgrade
  made by the plugin meanwhile is noticed at the next call.
- It carries its own SQLite, 3.51.3 or later, which has the fix for the rare
  corruption when two programs write at once. The plugin uses the `sqlite3` on the
  person's machine, so the README says which versions have the fix.
- Text and times are written exactly as the plugin writes them, since both compare
  them as text.
- Every write is one `BEGIN IMMEDIATE` transaction and waits up to five seconds
  for another's, as the plugin's do. Every value is bound, never put into SQL.
- **None there:** it creates one of the present schema, version 4. A file that
  holds other tables is refused and left alone.
- **An older one:** refused, asking the person to open Claude Code with the
  plugin, which copies and upgrades it.
- **A newer one:** used when its `oldest_reader` allows, else refused, asking for
  a newer `ledger-pane`.
- It never prunes. The plugin does, when a session starts.

**Left for the next schema change:** someone without Claude Code has only the
server to upgrade with. No such upgrade exists until there is a version 5, which
waits for the plugin's move, when upgrading becomes the program's.

## Keeping the two sets of rules matching, until there is one

`contract/ledger-pane/`, at the top of the repository, holds cases as JSON that
both programs' tests run. A rule is changed by changing its case first. Two sets:

- **What is written.** A starting ledger, steps (open, edit, settle, track, update,
  answer, take what is waiting), each step's outcome, and the rows at the end, with
  names standing for the random IDs. Run against a real database, the plugin's
  through `store.ts`.
- **What is accepted.** A tool's input, and what it is read as or that it is
  refused: IDs, links, titles, and what each action needs.

The second needs the plugin's `tickets.ts` and `model.ts` run outside Claude Code,
which their imports prevent today. Naming each import's file with its extension is
enough: tried, with Node, the plugin's own tests and the type check.

Two more checks:

- A database each creates has the same schema.
- One ledger written by both in turn, and by both at once, loses nothing.

The words of replies are not shared; each program tests its own.

## Installing

| Way | For |
|---|---|
| Homebrew, from a tap of ours | macOS and Linux |
| `cargo install ledger-pane` | People with Rust and a C compiler, which SQLite needs |
| A download from a GitHub release | Anyone else: macOS and Linux, on ARM and Intel |

It is listed in the MCP registry as a `cargo` package. Whether a download needs
signing for macOS is found out before the first release. Creating the tap and
publishing to crates.io, GitHub and the registry each wait for the person's
approval.

The README gives an entry to paste for Zed and one for OpenCode, each tried before
it is written down, and one general entry for other clients, JetBrains and VS Code
among them, marked as not tried (D-548X). It says that some clients hide a
server's tools until asked for, and that Claude needs only the plugin.

## Moving the plugin onto the program

The second step. It gets a plan of its own once the server is in use; what follows
is its shape, so that the first step is built to fit.

- **The plugin calls the program** where it now runs `sqlite3`: one run for each
  request, a JSON object on standard input and one on standard output. It does not
  use the MCP server. Its own tools know which chat they are in, which nothing
  read says an MCP server is told, and stay in Claude's sight.
- **What moves:** the database, its upgrades and the copy made before one, the
  tools' input and answers, `bd`, the person's tracker commands, and finding the
  project. About 2,900 lines of TypeScript go.
- **What stays**, since Claude Code requires it: noticing shell commands and
  question dialogs, putting the topic question, and drawing the pane.
- **The shared cases** run against the plugin calling the program, and must give
  what they gave before. Then the TypeScript rules and the second run of the cases
  are deleted.
- **Upgrading** becomes the program's work, for people without Claude Code too.
- **A computer without a build** cannot run the plugin's ledger. The pane says so,
  and which builds there are; the session's own work is untouched.

**How the right build reaches a computer** (D-7ARE). The plugin is released as a
zip attached to a GitHub release, holding every build, and the marketplace's entry
names it with its checksum (`archive` source). Claude Code refuses a file that
does not match. Claude Code chooses no file by system or processor, so a small
script in the plugin runs the build for the computer it is on. The repository
holds no builds.

Tried on 2026-12-22 with a stand-in of the same libraries, in a home folder of its
own, Claude Code 2.1.356 on an ARM Mac:

- Installed with the one command, a compiled program inside a plugin runs from the
  plugin's own code and as its MCP server, and the new one runs after an update.
  This was with a plugin fetched by git, from a release branch.
- From a zip on GitHub, that of a public plugin, scripts stay runnable, and a wrong
  checksum is refused.
- A build is about 4 MB, 1.9 MB compressed, and starts in 10 ms, as `sqlite3` does.
  macOS gave no warning.
- Passed over: a release branch, which keeps every build in the repository; and a
  download at first run, which fails without a network, and after one failure
  Claude Code went on skipping the server.

Not tried: Linux, and a zip of ours from a release.

A checkout no longer gives the released plugin, so a change is tried with
`claude --plugin-dir <the plugin's folder>`, which takes the place of the installed
one for that session.

## Stages

1. **The plugin's part of the server**: items raised through the server, their
   answers and changes, and the three changes above; the shared cases, run by the
   plugin. Released first. The server's README names it as the oldest plugin to
   use with it: one older still sends an agent's answer to Claude.
2. **The program, as the MCP server**, tried from this repository.
3. **Installing it**: the packages and the setup guide.
4. **The plugin onto the program**, planned separately.

A view for people without Claude Code comes after these.

## Still to try

- That our own zip, from a GitHub release, installs and runs, on a Mac and on
  Linux. Stage 4 rests on it.
- That the server answers OpenCode, which is left for later. `rmcp` 3.17 answered both the current
  protocol and clients of 2025-11-25 and 2024-11-05 in a test of its own.

## Tried in Zed

On 2026-12-22, on a copy of a ledger, with Zed's own agent and the plugin's pane
in a terminal beside it. Two decisions went the whole way: the agent recorded
each, the person answered one by an option and one by `Something else…`, and told
the agent that they had. It read the answer from the ledger, a reply of the
person's own words included, and settled the decision, and the open pane showed
it settled. The person filed the first chat's ledger session under a topic before
answering, and its answer still reached the agent.

Zed gives its servers to every agent run in it, and no setting of Zed's was found
that keeps one from some of them. A Claude chat there had each of the three tools
twice, the plugin's and the server's. With a rule in Claude Code's settings that
denies the server by its name, a new chat had the plugin's three alone. The
README gives the rule.

## Checking it

- The shared cases, the schema comparison and the two-program ledger, above.
- The protocol: each tool, each refusal, and a client that closes its input.
- The folder: a subfolder, a worktree, a folder outside a repository, a relative
  path, a missing one, and no `git`.
- Hostile text in titles, IDs, links and folders, as the plugin's tests have it.
- The plugin: an answer to the server's item never reaches Claude; one to Claude's
  own still does.
- Live, with Zed's own agent and with OpenCode: record, answer in the pane, see
  the agent told, settle, query. A model that does not use the tools unasked is
  asked to; its not doing so is no failure of this design.

## Calls made while writing this

These were not discussed; each can be changed:

- The name `ledger-pane`, and the program living in this repository.
- The plugin runs the program for each request, and not its MCP server.
- `session` is refused when it is a Claude Code session's own.
- Resolving, dropping and editing do not begin a session.
- `query_ledger` covers the project unless told otherwise, not the topic.
- The person's other changes to an agent's items are told to that agent, once.
- An older ledger is refused rather than upgraded.
- An answer from before a reopening no longer counts, in the pane too.
- Pruning keeps an open decision's latest answer.
