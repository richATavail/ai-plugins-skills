# ledger-pane: tickets from any tracker, and other agents

Status: approved by the person, 2026-12-21. Stage 1 is planned in
`docs/superpowers/plans/2026-12-21-ledger-tickets.md`.

## Intent

ledger-pane is a productivity tool for people working with AI agents. Its
primary target is Claude Code. Two things limit who it is useful to:

- It tracks beads only, so people using another tracker get decisions alone.
- Only Claude Code can write to it or read it, so other agents in an IDE cannot.

An issue, ticket or bead is the same thing to the ledger: an identifier in some
tracker. Recording one needs no integration with that tracker.

## Goals

- A **ticket** replaces the bead as the general item. Any tracker's will do.
- Beads lose nothing: automatic capture, live status, and expanding a bead to
  read it stay as they are.
- A person can configure commands, such as `gh` or `glab`, that fetch a
  ticket's status and content.
- Other agents use the same ledger through an MCP server.
- The Claude plugin still installs in one step and needs nothing else.

## Non-goals

- **Recording which agent raised an item.** It cannot be known reliably, and
  nothing would be done differently for knowing it.
- **Permanent storage for decisions.** The ledger is a working list. The agent
  decides what to do with an answer; settled items are still pruned.
- **Changing tickets in a tracker.** `p` still creates a decision bead in `bd`,
  and nothing else writes to any tracker.
- **Automatic capture for trackers other than `bd`.**
- **IDE panels.** These get a design of their own (see Stages).
- **Windows**, in this release: storage runs through the `sqlite3` command.

## Approaches

**Who holds the rules and the database code**

1. **The Claude plugin holds the core, and other tools are built from it**
   (chosen). One-step install. A fix reaches each tool only when it is rebuilt
   and updated.
2. A standalone `ledger` program that everything calls. One place for upgrades,
   but Claude Code users must install a second thing.

**How other trackers are supported**

1. **A general ticket, with optional commands per tracker** (chosen). Works with
   any tracker at once. Without automatic capture, a ticket appears only if the
   agent records it.
2. An integration per tracker. Automatic, but each must be built and maintained.

## Tickets

| Field | Meaning | Example |
|---|---|---|
| tracker | Any lowercase name | `bd`, `github`, `jira` |
| ID | Unique within that tracker | `ps-rff`, `owner/repo#12`, `PROJ-41` |
| title | As last reported | `Fix the parser` |
| link | Optional `https` address | `https://github.com/…/issues/12` |
| status | The tracker's own word, optional | `In Progress` |
| open or closed | Whether it is outstanding | open |
| reported | When the status was last reported | Dec 21 |

A ticket is identified by project, tracker and ID together, since two trackers
may both have a `PROJ-41`. A GitHub ID includes its repository, since `#12`
alone is ambiguous. Tracker names are free text, so a new one needs no change to
the database.

### Recording one

Beads are still captured from `bd` commands. For everything else, and for
agents whose commands the ledger cannot see, there is a new tool:

`record_ticket`

| Input | Required | Notes |
|---|---|---|
| `tracker` | yes | |
| `id` | yes | |
| `title` | when new | |
| `url` | no | `https` only |
| `status` | no | the tracker's own word |
| `is_open` | no | true when new |

Recording a ticket already tracked updates the fields given. For `bd`, what `bd`
reports wins over what the agent says. The system prompt section tells Claude to
record tickets it creates in trackers other than `bd`.

### Reading them

`query_ledger` takes `kind: ticket`. `kind: bead` still works, and means tickets
whose tracker is `bd`. A ticket's line names its tracker unless that is `bd`.

### In the pane

```
● ps-rff Let Claude query the ledger [in_progress]
● github owner/repo#12 Fix the parser [OPEN]
● jira PROJ-41 Fix login [In Progress, as of Dec 21]
```

`as of` appears when the status did not come from a successful check at the last
refresh.

| Ticket | Expanding it shows |
|---|---|
| Bead | `bd show`, exactly as now |
| Tracker with a content command | That command's output |
| Tracker without one, or whose command fails | Title, link, last status and its date, with the reason for a failure |

The person can mark a ticket done with `r` when its tracker cannot be asked about
it: there is no status command, or the ticket has no link the command can use.
Otherwise the tracker is the authority and says itself when the ticket is closed.
`o` reopens any done ticket, since closed tickets are not checked again and one
reopened in its tracker would otherwise stay done. Beads have neither key.

## Tracker commands

The commands are settings, not code. A tracker's command line or output will
change over time; when it does, the person edits their settings and nothing
needs a new release of the ledger. So no tracker but `bd` is built in, and the
ledger knows nothing of `gh`, `glab` or any other tool.

The core is handed these settings and does not know where they came from, so any
host can supply them. Every host reads the same file by default, so a tracker is
set up once:

| Host | Where the settings come from |
|---|---|
| Claude plugin | `~/.claude/ledger-pane/trackers.json`, beside the database, or the file its `trackers_file` option names |
| MCP server, and IDE panels later | The same file, or another named with `--trackers` when it is started |

For example:

```json
{
  "gitlab": {
    "links": ["https://gitlab.com/"],
    "status": {
      "run": ["glab", "issue", "view", "{url}", "--output", "json"],
      "title": "title",
      "state": "state",
      "closed": ["closed"]
    },
    "content": ["glab", "issue", "view", "{url}"]
  }
}
```

- `run` and `content` are argument lists. `{id}` and `{url}` are filled in.
- `title` and `state` name fields of the JSON object the command prints;
  `closed` lists the states that mean closed.
- `links` lists the address prefixes a ticket's link must have before it is used
  in a command. It is required when a command uses `{url}`.
- Both commands are optional. `bd` stays built in and cannot be redefined: its
  automatic capture reads what its commands print, which settings cannot
  describe.
- The README gives entries to copy for GitHub (`gh`) and GitLab (`glab`), as
  examples and not as something the ledger keeps up to date.
- The file is read again at each refresh, so an edit needs no restart.
- An invalid entry is ignored, and the pane says which and why.

**Why a file of its own.** Claude Code keeps plugin settings under
`pluginConfigs` in `~/.claude/settings.json`, which holds only simple values:
text, numbers, yes or no, or a list of text. A tracker's entry does not fit, but
the path of a file does, so `trackers_file` is an ordinary plugin option beside
`retention_days` and `background`. It is safe there: Claude Code ignores
`pluginConfigs` in a project's settings, so a cloned repository cannot set it.
The per-plugin data folder is not used, since Claude Code deletes it by default
when the plugin is uninstalled.

### Safety

- Commands are never read from a project's files, and no ledger tool can set
  them. A cloned repository cannot make the pane run anything.
- Commands run without a shell. An ID or link that starts with `-`, or contains
  whitespace or control characters, is refused when recorded.
- **Limit:** an agent the person has allowed to edit files in their home folder
  could edit this file. The ledger does not defend against that; the agent's own
  permission settings do.

### Refreshing

Best effort, when the pane opens and when `query_ledger` lists tickets:

- `bd` is asked about all its tickets in one call, as now.
- Other trackers take one call per ticket, so only open tickets are checked, at
  most 20 per refresh, least recently checked first, four at a time, and none
  checked in the last five minutes. Each call has a 15-second limit.
- A failure keeps the last known status and its date. It never marks a ticket
  closed or gone: a failed login looks the same as a missing ticket.
- The pane draws at once and updates as answers arrive.

## Database: version 4

- `items`: kind `bead` becomes `ticket`. New columns: `tracker` (`bd` for
  existing beads, empty for decisions), `url`, `reported_at`, `checked_at`. The
  primary key becomes project, tracker and ID.
- `events`: gains `tracker`; the actor `bd` becomes `tracker`.
- The `kind` constraint is dropped, so a new kind needs no table rebuild.
- Existing databases are migrated in one transaction, as before.

### Living with other versions

Several tools, updated separately, will share this file. Today any newer
database is refused. From this version:

- The database records the oldest version that can still use it. A tool opens a
  newer database if it is at least that version, and otherwise refuses it.
- Reading skips item kinds it does not know. Today an unknown kind would be
  misread as a decision.
- A change that only adds something leaves the oldest usable version alone.

This ships in the Claude plugin **before** any other tool, since copies already
installed cannot be given the rule afterward. Version 4 itself is not usable by
1.0.0, which checks the version only when a session starts. A session already
running the old plugin when the database is migrated keeps recording decisions,
but cannot record beads (its pane says why) and shows existing beads as
decisions, until it is reloaded. Nothing in the database is damaged.

## MCP server

A local program for agents other than Claude Code, built from the plugin's core
and run by Node, using the same database.

- **Tools:** `record_decision`, `record_ticket`, `query_ledger`, with the same
  rules as in Claude Code. As there, no tool clears, moves or files anything.
- **Project:** the repository of the folder the agent names in each call.
  Without one, the folder given with `--project` when the server was started,
  else the call is refused rather than guessed at.
- **Ledger session:** made by the first call of a chat that records something,
  in Unsorted, and returned to the agent, which gives it in its later calls. The
  person files it under a topic from the pane. (See the trial's results below.)
- **Answers:** an answer given in the pane goes to the Claude session the pane is
  open in. Other agents see it, marked not yet settled, when they next query.
- **Setup:** documented for Zed, JetBrains (Junie) and VS Code (Copilot), and
  listed in the official MCP registry. No Zed extension: Zed plans to deprecate
  MCP extensions in favor of that registry.

It does not need Claude Code, but without it there is no pane until an IDE panel
or another viewer exists.

## Wording

The pane and tools stop assuming Claude recorded everything: `Raised in S-3PZ8,
Dec 21` and `Edited, Dec 22` replace the texts naming Claude. Confirmations say
tickets in their trackers are untouched, rather than beads in `bd`.

## Stages

1. **Tickets in the Claude plugin**: database version 4, the version rule,
   `record_ticket`, the pane, tracker commands, wording. Released as 2.0.0, since
   1.0.0 cannot open the database afterward.
2. **MCP server**, starting with the trial below.
3. **IDE panels**: designed after stage 2 shows other agents use the ledger well.
   A web view shared by JetBrains and VS Code; Zed cannot draw panels.

## To settle by trial, before stage 2 is built

- Whether an IDE runs one server per chat or shares one. If shared, separate
  chats land in one ledger session.
- Whether other agents record decisions and tickets without being reminded. If
  they rarely do, stage 3 is not worth building.
- Whether Claude, run inside Zed, sees both the plugin's tools and the MCP
  server's, and what to do about the duplicates.

## Results of the first trial, 2026-12-22

A throwaway server with the three tools and test data of its own, used through
Copilot CLI 1.0.129 on a made-up project. Each chat put five prompts: choose how
to store data, answer, write a note, file an issue, choose again. A new chat then
asked what was open. Every prompt was a new run of the server. 55 chats: 31 on
three hosted models that are not Claude, 21 on Claude Haiku 4.5, 3 on a local
Qwen3 8B.

**What the design controls**

| | Result |
|---|---|
| Folder | Right in 218 of 222 calls. The other 4 were refused: one left out, three with a space put into the path. None reached a wrong project. |
| Ledger session given back | 101 of 104 later calls. The other 3 left it out. |
| Settling the right decision | 31 of 31 |

**What the model decides: using the ledger unasked**

| Model | Chats | First decision | Ticket | Second decision |
|---|---|---|---|---|
| gpt-5.3-codex | 2 | 2 | 2 | 2 |
| mai-code-2 | 6 | 6 | 6 | 6 |
| mai-code-2-flash | 15 | 15 | 15 | 14 |
| claude-haiku-4.5 | 13 | 0 | 0 | 0 |
| qwen3:8b | 2 | 0 | 0 | 0 |

Asked at the start of the chat to use the ledger, Haiku recorded every ticket (8
of 8) but few decisions (3 of 16), and Qwen its ticket and no decision (1 chat).
Every model looked in the ledger when asked what was open (55 of 55).

**What follows**

- The agent names its folder and gives back its session. A session per run would
  have made a new one for every prompt here, since each was a run of its own.
- The tool descriptions must carry the guidance. Copilot does not show a server's
  general instructions by default, and showing them changed nothing in the 7 chats tried.
- No placeholder in a description: models copied `S-XXXX` or made up an ID in
  their first call. With other words, none did in 13 further chats that recorded.
  They also left out the action, so a title without one is taken as `open`.
- An empty answer must say that the ledger lists only what was recorded. Haiku,
  having recorded nothing, told the person that nothing was open.
- Copilot hides an MCP server's tools from some models until they search for
  them; `"deferTools": "never"` in the server's entry shows them. It did not make
  Haiku record, but the setup guide should give it.
- Models differ, and wording did not change that. The guide should say that small
  models may record only what they are asked to, or nothing.

**Limits:** one client, one small project, short chats but for three of fifteen
prompts, and a prompt that asks for options outright, which is the easiest case.
Not tried: whether an IDE shares a server between chats, long chats that are
compacted, and Claude in Zed beside the plugin's own tools.

## Checking stage 1

- The migration, on a recorded version 3 database: every bead, decision, event
  and link kept.
- Every existing bead behavior, unchanged: capture, refresh, `bd show`, promote.
- Two trackers with the same ID in one project stay separate.
- Tracker commands: success, failure, timeout, not installed, bad JSON, a link
  outside `links`, and an ID starting with `-`.
- Live: each entry the README gives, against a real issue. `gh`'s commands have
  been tried; for `glab`, only its documentation has been read.

## Calls made while writing this

These were not discussed; each can be changed:

- The tool is a separate `record_ticket`, not part of `record_decision`.
- The refresh limits: 20 tickets, four at a time, five minutes.
- `r` applies only to open tickets their tracker cannot be asked about; `o` to any
  done ticket. Neither applies to beads.
- The database stays in `~/.claude/ledger-pane`, though I earlier suggested
  moving it, since Claude Code is the primary target.
- `p` still promotes to `bd` only.
