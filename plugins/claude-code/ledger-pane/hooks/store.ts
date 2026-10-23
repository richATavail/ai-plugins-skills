/**
 * The ledger's database, and the only module that speaks SQL.
 *
 * The ledger lives in one SQLite file shared by every session on the
 * machine, so parallel sessions in one project see each other's items. A
 * hooks module has neither Node nor native modules, so each script runs
 * through the `sqlite3` command-line shell: a {@link Runner} hands it the
 * SQL on standard input and returns what it printed under `-json`. The
 * runner is passed in rather than built here, so the plugin runs scripts
 * through `$.process.run` and the integration test through Node's own
 * child processes, both on these same statements.
 *
 * User text never becomes SQL. Each script's values travel as one JSON
 * document written as a single SQL string literal ({@link literal}), and
 * the statements read fields out of it with `json_extract`.
 *
 * Every script prints the rows of at most one statement: `sqlite3 -json`
 * prints each statement's rows as an array of its own, and the parser
 * reads exactly one.
 */
import type { BeadItem, DecisionItem, DecisionStatus, Item, ItemKey, Source } from '../types'

/**
 * Runs one SQL script against the database and returns its `-json` output;
 * rejects with a {@link LedgerDbError} carrying `sqlite3`'s standard error
 * when the script fails, which `-bail` makes the first failing statement.
 */
export type Runner = (sql: string) => Promise<string>

/** The schema this module reads and writes, kept as the database's `user_version`. */
export const SCHEMA_VERSION = 1

/**
 * Prepended to every script. `.timeout` makes a writer wait up to five
 * seconds for another session's transaction rather than fail at once;
 * foreign keys are off by default in SQLite and per connection.
 */
export const PRELUDE = '.timeout 5000\nPRAGMA foreign_keys = ON;\n'

/**
 * The tables. `projects` names each project once; `items` holds both
 * kinds, a bead's row caching what `bd` last said of it; `events` records
 * every change with who made it, and the person's changes wait there,
 * undelivered, until the session they were made in tells Claude of them.
 */
const SCHEMA = `
CREATE TABLE IF NOT EXISTS projects (
  root TEXT PRIMARY KEY,
  remote TEXT,
  first_seen TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS items (
  project TEXT NOT NULL REFERENCES projects(root),
  id TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('decision', 'bead')),
  title TEXT NOT NULL,
  status TEXT NOT NULL,
  options TEXT NOT NULL DEFAULT '[]',
  resolution TEXT,
  source TEXT NOT NULL,
  promoted_to TEXT,
  session_id TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  settled_at TEXT,
  PRIMARY KEY (project, id)
);
CREATE TABLE IF NOT EXISTS events (
  seq INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  item_id TEXT NOT NULL,
  title TEXT NOT NULL,
  session_id TEXT NOT NULL,
  at TEXT NOT NULL,
  actor TEXT NOT NULL CHECK (actor IN ('agent', 'person', 'bd')),
  action TEXT NOT NULL,
  detail TEXT,
  delivered INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS events_waiting ON events (session_id, delivered);
`

/** Who made a change: Claude, the person in the pane, or `bd` reporting a bead's state. */
export type Actor = 'agent' | 'person' | 'bd'

/** What a change did to an item. */
export type Action = 'opened' | 'resolved' | 'dropped' | 'reopened' | 'promoted' | 'tracked' | 'untracked' | 'refreshed'

/**
 * A change the person made in the pane that Claude has not yet been told
 * of. `title` is copied in at the time, since an untracked item's row is
 * gone by the time the note is composed.
 */
export type Note = {
  itemId: string
  title: string
  action: Action
  // The resolution, the reason, or the bead a decision was promoted to.
  detail: string | null
}

/** What `bd show --json` said of one bead. */
export type BeadState = { id: string; title: string; status: string }

/** The database cannot be used: `sqlite3` is missing, or a script failed. */
export class LedgerDbError extends Error {
  override name = 'LedgerDbError'
}

/**
 * A value as one SQL string literal holding its JSON: single quotes
 * doubled, which is the whole of SQLite's string-literal escaping.
 *
 * A NUL character in any string becomes U+FFFD first: `sqlite3` ends text
 * at a NUL, so it would otherwise cut the rest of the string off unseen.
 */
export const literal = (value: unknown): string =>
  `'${JSON.stringify(value, (_key, v: unknown) => (typeof v === 'string' ? v.replaceAll('\u0000', '�') : v)).replaceAll("'", "''")}'`

/** Reads the one array of rows a script printed; a script that printed none has no rows. */
export const rows = (stdout: string): Record<string, unknown>[] => {
  const text = stdout.trim()
  if (text === '') return []
  const parsed: unknown = JSON.parse(text)
  if (!Array.isArray(parsed)) throw new LedgerDbError(`sqlite3 printed something other than rows: ${text.slice(0, 200)}`)

  return parsed as Record<string, unknown>[]
}

/** Whether a bead's status takes it out of the outstanding group. */
export const isSettledBead = (status: string): boolean => status === 'closed' || status === 'gone'

/**
 * Prepares the database: WAL mode, so readers never wait on a writer, then
 * the tables, when the file is new. A database written by a newer schema
 * is refused rather than read as this one.
 */
export async function open(run: Runner): Promise<void> {
  await run('PRAGMA journal_mode = WAL;')
  const version = Number(rows(await run('PRAGMA user_version;'))[0]?.user_version ?? 0)
  if (version > SCHEMA_VERSION) {
    throw new LedgerDbError(`the database has schema ${version}; this plugin reads ${SCHEMA_VERSION}`)
  }
  if (version < SCHEMA_VERSION) {
    await run(`BEGIN IMMEDIATE;${SCHEMA}PRAGMA user_version = ${SCHEMA_VERSION};COMMIT;`)
  }
}

/** Records the project, or refreshes its origin URL when one is now known. */
export async function ensureProject(run: Runner, root: string, remote: string | null, now: string): Promise<void> {
  const v = literal({ root, remote, now })
  await run(`INSERT INTO projects (root, remote, first_seen)
VALUES (json_extract(${v}, '$.root'), json_extract(${v}, '$.remote'), json_extract(${v}, '$.now'))
ON CONFLICT (root) DO UPDATE SET remote = COALESCE(excluded.remote, projects.remote);`)
}

/** Every item of one project, or of every project when `project` is null; newest first. */
export async function load(run: Runner, project: string | null): Promise<Item[]> {
  const v = literal({ project })
  const found = rows(
    await run(`SELECT project, id, kind, title, status, options, resolution, source, promoted_to,
  session_id, created_at, updated_at, settled_at
FROM items
WHERE json_extract(${v}, '$.project') IS NULL OR project = json_extract(${v}, '$.project')
ORDER BY created_at DESC, id;`),
  )

  return found.map(toItem)
}

/** A row of `items` as the pane's {@link Item}. */
function toItem(row: Record<string, unknown>): Item {
  const common = {
    project: String(row.project),
    id: String(row.id),
    title: String(row.title),
    source: String(row.source) as Source,
    sessionId: String(row.session_id),
    createdAt: String(row.created_at),
    updatedAt: String(row.updated_at),
    settledAt: row.settled_at === null ? null : String(row.settled_at),
  }
  if (row.kind === 'bead') return { ...common, kind: 'bead', status: String(row.status) } satisfies BeadItem

  return {
    ...common,
    kind: 'decision',
    status: String(row.status) as DecisionStatus,
    options: JSON.parse(String(row.options)) as string[],
    resolution: row.resolution === null ? null : String(row.resolution),
    promotedTo: row.promoted_to === null ? null : String(row.promoted_to),
  } satisfies DecisionItem
}

/** The SQL that records one event; written into the same transaction as its change. */
function eventSql(
  key: ItemKey,
  title: string,
  sessionId: string,
  now: string,
  actor: Actor,
  action: Action,
  detail: string | null,
): string {
  const v = literal({ ...key, title, sessionId, now, actor, action, detail })
  return `INSERT INTO events (project, item_id, title, session_id, at, actor, action, detail)
VALUES (json_extract(${v}, '$.project'), json_extract(${v}, '$.id'), json_extract(${v}, '$.title'),
  json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'), json_extract(${v}, '$.actor'),
  json_extract(${v}, '$.action'), json_extract(${v}, '$.detail'));`
}

/** Four characters of Crockford's base32, which leaves out I, L, O and U. */
const ALPHABET = '0123456789ABCDEFGHJKMNPQRSTVWXYZ'

/**
 * A fresh decision ID, `D-` and four base32 characters: short enough to
 * type, and with about a million values, unlikely to collide within one
 * project; {@link openDecision} draws again when one does.
 */
export const decisionId = (random: () => number = Math.random): string =>
  `D-${Array.from({ length: 4 }, () => ALPHABET[Math.floor(random() * ALPHABET.length)]).join('')}`

/** What opening a decision takes: the rest of its row is filled in here. */
export type NewDecision = {
  project: string
  title: string
  options: string[]
  source: Source
  sessionId: string
  // A decision recorded already answered, as a question the dialog put is.
  status: DecisionStatus
  resolution: string | null
}

/**
 * Adds a decision under a fresh ID and returns that ID. The primary key
 * refuses a taken ID, and a refusal draws another, a few times over.
 */
export async function openDecision(run: Runner, decision: NewDecision, actor: Actor, now: string): Promise<string> {
  for (let attempt = 0; ; attempt += 1) {
    const id = decisionId()
    const v = literal({ ...decision, id, now, options: JSON.stringify(decision.options) })
    const settled = decision.status === 'open' ? 'NULL' : `json_extract(${v}, '$.now')`
    try {
      await run(`BEGIN IMMEDIATE;
INSERT INTO items (project, id, kind, title, status, options, resolution, source, session_id,
  created_at, updated_at, settled_at)
VALUES (json_extract(${v}, '$.project'), json_extract(${v}, '$.id'), 'decision',
  json_extract(${v}, '$.title'), json_extract(${v}, '$.status'), json_extract(${v}, '$.options'),
  json_extract(${v}, '$.resolution'), json_extract(${v}, '$.source'), json_extract(${v}, '$.sessionId'),
  json_extract(${v}, '$.now'), json_extract(${v}, '$.now'), ${settled});
${eventSql({ project: decision.project, id }, decision.title, decision.sessionId, now, actor, 'opened', null)}
COMMIT;`)
      return id
    } catch (error) {
      const isTaken = error instanceof LedgerDbError && error.message.includes('UNIQUE constraint failed')
      if (!isTaken || attempt === 4) throw error
    }
  }
}

/** A decision's new standing; `promotedTo`, when absent, is left as it was. */
export type DecisionChange = {
  status: DecisionStatus
  resolution: string | null
  promotedTo?: string
}

/**
 * Changes a decision's standing and records who did it; returns false when
 * the project has no such decision. A change by the person waits as a
 * {@link Note} for the session it was made in. The event copies its title
 * from the row, so it is written only when the row exists.
 */
export async function changeDecision(
  run: Runner,
  key: ItemKey,
  change: DecisionChange,
  actor: Actor,
  action: Action,
  sessionId: string,
  now: string,
): Promise<boolean> {
  const v = literal({ ...key, ...change, promotedTo: change.promotedTo ?? null, now })
  const e = literal({ sessionId, now, actor, action, detail: change.promotedTo ?? change.resolution })
  const found = rows(
    await run(`BEGIN IMMEDIATE;
UPDATE items SET
  status = json_extract(${v}, '$.status'),
  resolution = json_extract(${v}, '$.resolution'),
  promoted_to = COALESCE(json_extract(${v}, '$.promotedTo'), promoted_to),
  updated_at = json_extract(${v}, '$.now'),
  settled_at = CASE WHEN json_extract(${v}, '$.status') = 'open' THEN NULL
    ELSE COALESCE(settled_at, json_extract(${v}, '$.now')) END
WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.id') AND kind = 'decision'
RETURNING id;
INSERT INTO events (project, item_id, title, session_id, at, actor, action, detail)
SELECT project, id, title, json_extract(${e}, '$.sessionId'), json_extract(${e}, '$.now'),
  json_extract(${e}, '$.actor'), json_extract(${e}, '$.action'), json_extract(${e}, '$.detail')
FROM items
WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.id') AND kind = 'decision';
COMMIT;`),
  )

  return found.length > 0
}

/** Starts tracking a bead the session created; a bead already tracked is left as it is. */
export async function trackBead(run: Runner, project: string, bead: BeadState, sessionId: string, now: string): Promise<void> {
  const v = literal({ project, ...bead, sessionId, now })
  const settled = isSettledBead(bead.status) ? `json_extract(${v}, '$.now')` : 'NULL'
  await run(`BEGIN IMMEDIATE;
INSERT INTO items (project, id, kind, title, status, source, session_id, created_at, updated_at, settled_at)
VALUES (json_extract(${v}, '$.project'), json_extract(${v}, '$.id'), 'bead', json_extract(${v}, '$.title'),
  json_extract(${v}, '$.status'), 'shell', json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'),
  json_extract(${v}, '$.now'), ${settled})
ON CONFLICT (project, id) DO NOTHING;
${eventSql({ project, id: bead.id }, bead.title, sessionId, now, 'bd', 'tracked', null)}
COMMIT;`)
}

/**
 * Writes what `bd` now says of tracked beads: each found one's title and
 * status, and `gone` for each asked about that `bd` did not find. Beads
 * not tracked are left alone.
 */
export async function refreshBeads(
  run: Runner,
  project: string,
  found: BeadState[],
  missing: string[],
  now: string,
): Promise<void> {
  const states = [...found, ...missing.map(id => ({ id, title: null, status: 'gone' }))]
  if (states.length === 0) return
  const v = literal({ project, now, states })
  await run(`UPDATE items SET
  title = COALESCE(json_extract(s.value, '$.title'), items.title),
  status = json_extract(s.value, '$.status'),
  updated_at = json_extract(${v}, '$.now'),
  settled_at = CASE WHEN json_extract(s.value, '$.status') IN ('closed', 'gone')
    THEN COALESCE(items.settled_at, json_extract(${v}, '$.now')) ELSE NULL END
FROM json_each(json_extract(${v}, '$.states')) AS s
WHERE items.project = json_extract(${v}, '$.project') AND items.kind = 'bead'
  AND items.id = json_extract(s.value, '$.id');`)
}

/** The IDs of a project's tracked beads that `bd` may still change: every one not `gone`. */
export async function trackedBeads(run: Runner, project: string): Promise<string[]> {
  const v = literal({ project })
  const found = rows(
    await run(`SELECT id FROM items
WHERE project = json_extract(${v}, '$.project') AND kind = 'bead' AND status <> 'gone';`),
  )

  return found.map(row => String(row.id))
}

/** Stops tracking an item: its row goes, and the person's untracking waits as a {@link Note}. */
export async function untrack(run: Runner, key: ItemKey, title: string, sessionId: string, now: string): Promise<void> {
  const v = literal(key)
  await run(`BEGIN IMMEDIATE;
DELETE FROM items WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.id');
${eventSql(key, title, sessionId, now, 'person', 'untracked', null)}
COMMIT;`)
}

/**
 * The person's changes in this session that Claude has not been told of,
 * oldest first, marked told in the same transaction so no prompt carries
 * one twice.
 */
export async function takeNotes(run: Runner, sessionId: string): Promise<Note[]> {
  const v = literal({ sessionId })
  const found = rows(
    await run(`BEGIN IMMEDIATE;
SELECT item_id, title, action, detail FROM events
WHERE session_id = json_extract(${v}, '$.sessionId') AND actor = 'person' AND delivered = 0
ORDER BY seq;
UPDATE events SET delivered = 1
WHERE session_id = json_extract(${v}, '$.sessionId') AND actor = 'person' AND delivered = 0;
COMMIT;`),
  )

  return found.map(row => ({
    itemId: String(row.item_id),
    title: String(row.title),
    action: String(row.action) as Action,
    detail: row.detail === null ? null : String(row.detail),
  }))
}

/**
 * Deletes settled items, and events, older than `cutoff` (ISO 8601).
 * Outstanding items are never pruned: only the person drops those.
 */
export async function prune(run: Runner, cutoff: string): Promise<void> {
  const v = literal({ cutoff })
  await run(`BEGIN IMMEDIATE;
DELETE FROM items WHERE settled_at IS NOT NULL AND settled_at < json_extract(${v}, '$.cutoff');
DELETE FROM events WHERE at < json_extract(${v}, '$.cutoff');
COMMIT;`)
}
