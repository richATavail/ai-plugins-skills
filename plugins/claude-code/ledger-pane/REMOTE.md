# ledger-pane: a remote copy for the phone

## Preface

This is the plan for giving `ledger-pane` a remote copy of the ledger,
so the person can read it from the Claude mobile app when no session is
open on their computer. It is written to be read cold, beside
`DESIGN.md`, which stays authoritative for the ledger itself: §1 says
what the feature is, §2 defines the targets and every identity rule, §3
what leaves the machine, §4 how it is sent, §5 and §6 the two targets,
§7 the page, §8 security, §9 configuration, §10 answering from the phone
(a later phase), §11 structure, §12 checking it, §13 what must be
settled by trial, §14 open questions, §15 the roadmap, §16 the change
log.

It is a brainstorm turned into a plan: nothing here is built, and
nothing in §13 has been tried yet.

## 1. Introduction

**What it is.** An optional **replica**: a copy of the ledger kept at a
remote **target**, pushed from the person's computers and readable from
the Claude mobile app. Two targets are offered:

- **Service** (§6): a small HTTPS service the person runs. It holds the
  replica, takes pushes from the plugin, and serves the replica over MCP
  as a claude.ai custom connector, behind the person's own login. Claude
  in the mobile app can then answer "what is open in wovenspec?", and a
  page can draw the tiers through that connector.
- **Artifact** (§5): the database of a private claude.ai artifact, for
  those who cannot or will not run infrastructure. No server, no
  hosting, gated by the person's claude.ai account; weaker on every
  security property the person controls (§8), and pushed by Claude
  rather than by the plugin.

The same page (§7) draws either target.

**The problem.** The ledger lives in one SQLite file on one computer
(`DESIGN.md` §8.1). The pane shows on the phone only through a Remote
Control session to that computer, so with the computer asleep, or the
work spread over several computers, the outstanding decisions and beads
cannot be seen from the phone at all.

**What it is not.**

- A second source of truth. Each computer's `ledger.db` stays the
  authority for its own items. The replica is a copy that may lag; it
  never overwrites a local row. In the later phase (§10) the phone can
  suggest an answer, which the computer and Claude act on.
- A sync between computers. Several computers may push to one target,
  and the replica shows all of them, but no computer pulls another's
  items into its own ledger.
- Public. Every target is private to its one person; sharing the page
  shows nothing to anyone else (§8).

**Questions it answers.**

- From the phone, with the laptop closed: which projects have decisions
  waiting on me?
- What did I leave open in this topic, across my two computers?
- (Later) Can I answer that decision now, so the next session picks it
  up?

## 2. Targets and identity

| Term | What it is |
|---|---|
| Replica | The copy of the ledger at a target: projects, topics, ledger sessions and items, as filtered by §3 |
| Target | Where the replica is kept: `service` or `artifact` |
| Machine | One computer's `ledger.db` that pushes to the target |
| Push | Sending a machine's changes since its last acknowledged push |
| Outbox | The rows a machine has yet to push (§4.1) |

### 2.1 Identity rules

Local identity (`DESIGN.md` §2.1) uses a project's root path, which
differs between computers and says nothing to the phone. The replica
adds:

- **Machine**: `M-` and eight base32 characters, drawn once and kept in
  `ledger.db` (§4.1). Its display name is the computer's host name,
  which the person can change.
- **Remote project key**: the project's origin URL, normalized: scheme,
  credentials, port and a trailing `.git` taken away, the host
  lowercased (`git@github.com:acme/app.git` and
  `https://token@github.com/acme/app` both become `github.com/acme/app`).
  Credentials are always taken away before anything is stored or sent:
  an origin URL can carry a token. A project with no origin is
  `local/<machine>/<root>`, and is never merged across machines.
- **Project display name**: the root's last folder, as the pane names
  it; when two keys share one, the key's last two segments.
- **Replica keys**: topics, ledger sessions and items keep their local
  IDs, under the remote project key: (key, `T-…`), (key, `S-…`), (key,
  item ID). Two machines can each have drawn `T-A9Z6` in one project, so
  the replica's primary keys also carry the machine; the page merges a
  project's topics of the same name across machines into one row.
- **Beads** are keyed by their `bd` ID under the project key. When two
  machines push the same bead, the later `updated_at` wins for its
  cached title and status.

## 3. What leaves the machine

Each push sends rows of `projects`, `topics`, `sessions` and `items`;
`session_links` and `events` never leave. How much of each row leaves is
set by `remote_detail` (§9):

| Field | `outline` | `titles` (default) | `full` |
|---|---|---|---|
| Project key and display name | ✓ | ✓ | ✓ |
| Topic and session names, dates, archived and finished state | ✓ | ✓ | ✓ |
| Item ID, kind, status, timestamps | ✓ | ✓ | ✓ |
| Item title, bead title | | ✓ | ✓ |
| Decision options and resolution | | ✓ | ✓ |
| Session opening prompt (`first_prompt`) | | | ✓ |

`outline` still lets the phone show counts ("2 ? · 3 ●" per project and
topic) and that something is waiting, without any of its text.

Projects are sent only when they pass `remote_projects` (§9), so a
client's repository can be kept off the replica entirely. A project
taken off the list is deleted from the replica at the next push.

## 4. Pushing

### 4.1 The outbox (schema v4)

The plugin records what changed rather than diffing the whole ledger.
Schema v4 adds, by migration as in `DESIGN.md` §8.2:

```sql
CREATE TABLE replica (            -- one row: this machine and its target
  machine      TEXT NOT NULL,     -- M-XXXXXXXX
  machine_name TEXT NOT NULL,
  target       TEXT,              -- null, 'service' or 'artifact'
  pushed_seq   INTEGER NOT NULL DEFAULT 0,  -- last outbox seq the target acknowledged
  pushed_at    TEXT,
  failure      TEXT               -- the last push's failure, null after a success
);
CREATE TABLE outbox (
  seq     INTEGER PRIMARY KEY,
  tbl     TEXT NOT NULL CHECK (tbl IN ('projects', 'topics', 'sessions', 'items')),
  project TEXT NOT NULL,          -- local root
  id      TEXT NOT NULL,          -- row ID within the project; the root again for projects
  op      TEXT NOT NULL CHECK (op IN ('upsert', 'delete')),
  at      TEXT NOT NULL
);
```

`AFTER INSERT`, `UPDATE` and `DELETE` triggers on the four tables add an
outbox row, so every writer, pruning included, is covered without
`store.ts` naming the replica at each write. A push reads the outbox past
`pushed_seq`, collapses it to the last operation per row, reads the
current rows for the upserts, filters them by §3, and sends one batch.
The target acknowledges the highest `seq` it applied; the plugin then
advances `pushed_seq` and deletes the outbox rows at or below it. A
batch is idempotent, so a push repeated after a lost acknowledgement is
harmless.

The triggers fire only while `replica.target` is set; with no target,
the feature costs nothing. Setting a target, or changing `remote_detail`
or `remote_projects`, queues a **full push**: every row, sent as one
replace of this machine's part of the replica.

### 4.2 When

- For `service`, by the plugin itself: after a write, debounced to one
  push per few seconds; when a turn ends; and at session start, which
  sends what an offline computer collected. A push never blocks or
  fails a hook, following `DESIGN.md` §4: it runs after `next(e)`, and
  its failure goes to the debug log and to `replica.failure`.
- For `artifact`, by Claude (§5.2), because a hooks module cannot call
  the artifacts tools.

### 4.3 Failure shown

While `replica.failure` is set, the pane shows one line beneath the
counts, as it does for a `bd` refresh that failed (`DESIGN.md` §3):
`Remote copy not updated since Dec 11 14:02: <reason>`. The next push
that succeeds takes it away. The page (§7) shows the same staleness from
its side, from the time of each machine's last push.

## 5. Target: artifact

For a person with no infrastructure. The replica is the database of one
private artifact; the page (§7) is that artifact's page.

### 5.1 Setting it up

`/ledger remote artifact` has Claude publish the page from the plugin's
`remote/page/` folder, declare its `db` capability with rules that give
reading and writing to the owner alone, and record the artifact's slug
in `remote_artifact`. The person opens the link once on the phone.

```
db: { rules: [ { path: "ledger", read: "owner", write: "owner" } ] }
```

Documents are kept one per row, since a document has a size cap and a
growing project would outgrow one:
`ledger/<machine>/projects/<key>`, `…/topics/<key>~<id>`,
`…/sessions/<key>~<id>`, `…/items/<key>~<id>`, and
`ledger/<machine>/state` with `pushed_seq` and `pushed_at`. Keys are
encoded to be safe as path segments.

### 5.2 Pushing through Claude

The plugin registers one more tool, `ledger_replica`, for this target
only:

| Action | Effect |
|---|---|
| `pending` | Returns the next batch from the outbox as the documents to write and delete, and the batch's highest `seq` |
| `ack` | Takes that `seq`; advances `pushed_seq` |

Claude writes the batch with the artifacts tools (`db_write`, and
deletes), then calls `ack`. This costs a turn's worth of tool calls, so
it runs:

- when the person types `/ledger remote push`;
- and, if `remote_auto_push` is on, once at the end of a session whose
  outbox is not empty: the `Stop` hook adds a short instruction to push.
  It is off by default, because it spends the person's tokens and takes
  the session's last turn.

The page therefore lags the ledger by up to a session, and says so
(§7).

### 5.3 What the person gives up

Stated in the README, and shown once when the target is chosen:

- The data is held by Anthropic, under the artifact's rules. Rules are
  not encryption: anyone who becomes the artifact's owner or editor can
  publish looser rules or other code and read it.
- Transport security is Anthropic's. TLS 1.3 cannot be required or
  checked by the person.
- Updates need Claude and a turn, so the copy is behind.
- Only the page reads it. Claude in mobile chat cannot answer from it
  unless the artifacts connector is offered there (§13).

## 6. Target: service

The recommended target. A service the person runs, single-owner by
design.

### 6.1 Parts

| Part | Who reaches it | Auth | Does |
|---|---|---|---|
| `POST /v1/push` | Each machine's plugin | Machine token, write-only | Applies a batch; answers with the `seq` applied |
| `GET /v1/state` | Each machine's plugin | Machine token | This machine's `pushed_seq`, for recovery after a lost acknowledgement |
| `/mcp` | claude.ai, for the connector and the page | OAuth 2.1, as MCP's authorization spec requires | The read tools below |
| Authorization server | The person's browser, once per device | The person's identity provider | Issues the connector's tokens and the machine tokens |
| Store | The service alone | | The replica: SQLite or Postgres |

MCP tools, read-only in the first phase:

| Tool | Input | Returns |
|---|---|---|
| `ledger_overview` | none | Projects with outstanding counts, and each machine's last push |
| `ledger_list` | `project`, optional `topic`, `session`, `include_done` | The tier's rows, as the pane would list them |
| `ledger_item` | `project`, `id` | One item's detail: options, resolution, origin |

`project` takes the display name or the key, as `record_decision` takes
a project (`DESIGN.md` §4.3); a name two keys share is refused, naming
both.

### 6.2 Machine tokens

`/ledger remote service <url>` connects a computer by the OAuth device
flow (RFC 8628): the plugin shows a short code and the URL to approve
it at; the person approves in a browser where they are signed in; the
service issues a token scoped to `push` for this machine alone. The
token is kept in the operating system's keychain (`security` on macOS,
`secret-tool` on Linux), never in `ledger.db`, settings or the plugin
folder. Each machine's token is listed and revocable at the service.

### 6.3 Pushing

The plugin runs `curl` through `$.process.run`:

```
curl --fail --silent --show-error --proto =https --tlsv1.3 \
     --max-time 15 --config - --data-binary @- <url>/v1/push
```

The `Authorization` header goes in through `--config -`, on standard
input with the body, never as an argument, where other processes on the
computer could read it.

### 6.4 The connector

The person adds `<url>/mcp` as a custom connector on claude.ai. claude.ai
runs the OAuth flow against the service's authorization server; the
service lets in only the identity it was set up for. From then on,
Claude in any surface where the connector is offered, the mobile app
among them (§13), can call the read tools, and the page (§7) can draw
from them through the viewer's own credentials.

### 6.5 Hosting

Not chosen (§14). It must be reachable from the public internet, since
claude.ai connects from Anthropic's servers: a home server behind a
VPN alone will not do, though one behind a public tunnel will. Options
to weigh: a serverless platform with a managed database, a small
container host, or a box the person already runs. The repository ships
the service as a reference implementation with a container image; the
person deploys it.

## 7. The page

One page for both targets, read-only in the first phase, made for a
phone first.

- It reads the replica through `db` (artifact) or through `mcp` calls to
  the ledger connector's tools (service), behind one small interface, so
  the drawing code does not know which.
- It draws the tiers as the pane does (`DESIGN.md` §5): all projects →
  project → topic → session, with outstanding counts, `show done`, and
  an item's detail on tap. Topics of the same name from different
  machines are one row (§2.1).
- It shows freshness at the top: each machine's last push, and a
  warning when one is older than a day.
- Every value from the replica is set as text, never markup.
- For the service target the page can be published by Claude under the
  person's account like any artifact; for the artifact target it is
  that artifact.

## 8. Security

| Property | Service | Artifact |
|---|---|---|
| Who can read the replica | The one identity the service allows, through the connector or page | The artifact's owner, by its `db` rules; Anthropic, as host |
| Who can write it | Machines holding a push token | The owner, through Claude |
| Transport | TLS 1.3 only, enforced by the service; `curl --tlsv1.3` on push | Anthropic's; not under the person's control |
| At rest | Encrypted volume or database encryption, the host's choice | Anthropic's storage |
| Credentials on the computer | One push token per machine, in the keychain | None beyond the person's Claude sign-in |
| Revocation | Per machine, per connector grant | Delete the artifact |
| Sharing the page | Shows nothing: a viewer's own connector has no access | Shows nothing: rules give reading to the owner alone |

Rules for both:

- **Least data.** `remote_detail` defaults to `titles`; the opening
  prompt never leaves without `full`; `remote_projects` keeps projects
  off.
- **Read-only from the phone** in the first phase. The connector's
  tokens carry no write scope until §10 is built, and then only the
  scope to queue an answer.
- **No end-to-end encryption.** Claude must read plaintext to answer
  from the connector, so the service sees it. A person who needs the
  service blind to the content should keep `remote_detail` at
  `outline`.
- **Hostile text.** Titles are typed by people and by Claude: the
  service stores them as values and the page draws them as text, as
  `store.ts` already does for SQL (`DESIGN.md` §8.1).
- **One owner.** The service refuses every identity but its owner's.
  Serving several people is not a goal.

## 9. Configuration

Added to `plugin.json`'s `userConfig`:

| Key | Values | Default | Meaning |
|---|---|---|---|
| `remote_target` | `none`, `service`, `artifact` | `none` | Where the replica goes |
| `remote_url` | HTTPS URL | | The service, for `service` |
| `remote_artifact` | slug | | The artifact, for `artifact`; set by `/ledger remote artifact` |
| `remote_detail` | `outline`, `titles`, `full` | `titles` | What leaves the machine (§3) |
| `remote_projects` | list of project keys or display names, each optionally `!`-prefixed | all | Which projects leave; `!name` keeps one off |
| `remote_auto_push` | boolean | `false` | For `artifact`: have Claude push at the end of a session (§5.2) |

The machine token is not configuration: it lives in the keychain (§6.2).

Commands, beside `/ledger`:

| Command | Does |
|---|---|
| `/ledger remote` | Shows the target, this machine, the last push and any failure |
| `/ledger remote service <url>` | Connects this computer to a service (§6.2) |
| `/ledger remote artifact` | Has Claude publish the page and set up the artifact target (§5.1) |
| `/ledger remote push` | Pushes now (by Claude, for `artifact`) |
| `/ledger remote off` | Stops pushing; asks before deleting this machine's part of the replica |

## 10. Later: answering from the phone

Not in the first phase; written down so the first does not block it.

- The page shows an open decision's options as the pane does
  (`DESIGN.md` §5.6). Choosing one queues an **answer** at the target:
  a `ledger_answer` tool on the service, or an `inbox/` document for the
  artifact.
- The machine that owns the decision takes its queued answers at
  session start and at `prompt.submit` (`GET /v1/inbox` for the
  service; the `pending` action of `ledger_replica` for the artifact)
  and hands them to Claude as the pane's answers are handed today: the
  answer is recorded as `answered` and Claude decides whether it settles
  the decision. Nothing at the target settles anything.
- An answer to a decision that is no longer open is shown to Claude as
  late and acted on by no one.
- The connector's tokens gain an `answer` scope, granted only when the
  person turns this on.

## 11. Structure

```
ledger-pane/
  hooks/replica.ts         the outbox, batching, filtering by §3, the two targets' push
  hooks/keychain.ts        reading and writing the push token
  hooks/register.tsx       gains /ledger remote, ledger_replica, the push hooks, the failure line
  hooks/store.ts           gains schema v4 and the outbox triggers
  remote/page/             the page of §7, one source for both targets
  remote/service/          the reference service: push API, MCP endpoint, authorization, store
  REMOTE.md                this plan
```

`replica.ts` is pure where it can be (batching, filtering, key
normalization), with the `curl` and keychain calls passed in, as
`store.ts` takes its `Runner`.

## 12. Checking it

- `replica.ts`: origin URL normalization, credentials stripped from
  every form; a batch collapsed to the last operation per row; each
  `remote_detail` level; a project kept off and then removed;
  idempotent batches.
- `store.ts` against a real `sqlite3`: the v3 → v4 migration; the
  triggers on insert, update, delete and pruning; no outbox rows with no
  target.
- The service: its own test suite; a TLS 1.2 client refused; a revoked
  machine token refused; a second identity refused at the connector.
- The page: drawn from a recorded replica for each target, hostile
  titles drawn as text.
- Live: a decision opened on the computer shows on the phone, through
  the page and through Claude in the mobile app, for each target.

## 13. To settle by trial

None of these has been tried. Each is a premise of the plan; a failure
changes the plan before code is written.

1. Custom connectors added on claude.ai are offered in the Claude mobile
   app, to chat and to artifact pages.
2. claude.ai's connector client negotiates TLS 1.3, so a service that
   allows nothing older does not lock it out.
3. An artifact page's `mcp` calls work in the mobile app.
4. A `db` rule can give `read: "owner"`, and a page viewed by the owner
   on the phone reads it.
5. The artifacts connector is or is not offered to Claude in mobile
   chat (it decides whether Claude can answer from the artifact
   target).
6. The size and count limits of an artifact's documents, against a
   ledger of a few thousand items.
7. `$.process.run` passes standard input to `curl` and reports its exit
   code, as it does for `sqlite3`.
8. A hooks module can reach the keychain through `security` and
   `secret-tool` without a prompt on every push.

## 14. Open questions

1. **Hosting and identity provider** for the reference service. Both
   shape how much of the OAuth work is ready-made.
2. **Default for `remote_projects`**: all projects (convenient) or none
   until listed (private by default).
3. **Machine names** on the page: the host name may say more than the
   person wants shown; perhaps a name chosen at setup.
4. **One page or two**: whether the service target's page should be a
   claude.ai artifact at all, or a page the service serves itself
   behind the same login.
5. **Retention at the target**: follow each machine's `retention_days`
   (pruning already reaches the replica through the triggers), or keep
   its own.

## 15. Roadmap

| Capability | Status | Bead | What's needed |
|---|---|---|---|
| Schema v4: machine, outbox, triggers | Planned | | §4.1 |
| Filtering by `remote_detail` and `remote_projects` | Planned | | §3 |
| Artifact target, pushed by Claude | Planned | | §5; trials 4 to 6 |
| Service target: push API, machine tokens | Planned | | §6.1 to §6.3; trials 7, 8 |
| Service target: MCP connector | Planned | | §6.4; trials 1, 2 |
| The page, for both targets | Planned | | §7; trial 3 |
| Answering from the phone | Deferred | | §10 |

## 16. Change log

- **2026-12-11.** First plan. Two targets behind one push: a service the
  person runs, recommended, serving the replica as a claude.ai connector
  with TLS 1.3 required; and an artifact's database for those without
  infrastructure, weaker and pushed by Claude. One page draws both.
  Read-only from the phone first; answering later, through the pane's
  existing answer path.
