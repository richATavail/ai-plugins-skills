/**
 * The ledger's database, and the only module that speaks SQL.
 *
 * The ledger lives in one SQLite file shared by every session on the
 * machine, so parallel sessions in one project see each other's items. A
 * hooks module has neither Node nor native modules, so each script runs
 * through the ledger's own program (`program.ts`): a {@link Runner} hands it
 * the SQL and returns the rows it gave. The runner is passed in rather than
 * built here, so the plugin runs scripts through `$.process.run` and the
 * integration test through Node's own child processes, both on these same
 * statements.
 *
 * User text never becomes SQL. Each script's values travel as one JSON
 * document written as a single SQL string literal ({@link literal}), and
 * the statements read fields out of it with `json_extract`.
 *
 * Every script asks for the rows of at most one statement, since the program
 * gives those of the last that had any.
 *
 * The tiers are tables: a project holds topics, a topic holds ledger
 * sessions (`sessions`), a ledger session holds items. A Claude Code
 * session finds the ledger session it writes to through `session_links`;
 * several may link to one.
 */
import type {
  Answer,
  Batch,
  ClearTarget,
  DecisionItem,
  DecisionStatus,
  Item,
  ItemKey,
  LedgerSession,
  NameSource,
  Question,
  QuestionKey,
  QuestionWords,
  SessionKey,
  Source,
  TicketItem,
  Topic,
  TopicKey,
} from '../types'
import type { Program } from './program.ts'

/** A row as the program gives it: each column's value by its name. */
export type Row = Readonly<Record<string, unknown>>

/**
 * Runs one SQL script against the database and returns its rows; rejects with
 * a {@link LedgerDbError} carrying SQLite's words when a statement fails,
 * after which none of the script runs. A write waits up to five seconds for
 * another session's to end, and foreign keys are held to.
 */
export type Runner = (sql: string) => Promise<readonly Row[]>

/** The runner that has `program` run scripts on the database at `path`. */
export const runnerOn =
  (program: Program, path: string): Runner =>
  async sql => {
    let given: unknown
    try {
      given = await program('sql', { database: path, sql })
    } catch (error) {
      throw new LedgerDbError(error instanceof Error ? error.message : String(error))
    }
    if (!Array.isArray(given)) throw new LedgerDbError('the ledger’s program gave something other than rows')

    return given as Row[]
  }

/** The schema this module reads and writes, kept as the database's `user_version`. */
export const SCHEMA_VERSION = 8

/**
 * The oldest schema whose tools can use a database of {@link SCHEMA_VERSION},
 * which the database itself records for tools older than it to read. It is
 * raised only by a change they cannot live with, not by one that adds.
 */
const OLDEST_READER = 4

/** The tracker a bead belongs to, for the migration from when every ticket was one. */
const BD = 'bd'

/**
 * The tiers' tables, which a database new to this module and one migrated
 * from the first schema both gain. `topics` and `sessions` are the
 * person's grouping; `session_links` ties each Claude Code session to the
 * ledger session it writes to.
 */
const TIER_TABLES = `
CREATE TABLE topics (
  project TEXT NOT NULL REFERENCES projects(root),
  id TEXT NOT NULL,
  name TEXT NOT NULL,
  archived_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (project, id)
);
CREATE UNIQUE INDEX topics_name ON topics (project, name COLLATE NOCASE);
CREATE TABLE sessions (
  project TEXT NOT NULL REFERENCES projects(root),
  id TEXT NOT NULL,
  topic TEXT,
  name TEXT NOT NULL,
  name_source TEXT NOT NULL CHECK (name_source IN ('date', 'prompt', 'person')),
  topic_asked_at TEXT,
  first_prompt TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (project, id),
  FOREIGN KEY (project, topic) REFERENCES topics(project, id)
);
CREATE TABLE session_links (
  claude_session TEXT NOT NULL,
  project TEXT NOT NULL,
  ledger_session TEXT NOT NULL,
  linked_at TEXT NOT NULL,
  PRIMARY KEY (claude_session, project),
  FOREIGN KEY (project, ledger_session) REFERENCES sessions(project, id)
);
`

/**
 * `items` as the third schema had it, under a name of its own: the first
 * schema's migration builds it beside the table it replaces.
 */
const TIERED_ITEMS = `
CREATE TABLE items_tiered (
  project TEXT NOT NULL REFERENCES projects(root),
  id TEXT NOT NULL,
  ledger_session TEXT NOT NULL,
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
  PRIMARY KEY (project, id),
  FOREIGN KEY (project, ledger_session) REFERENCES sessions(project, id)
);
`

/**
 * `items` as this schema has it, under `name`, so a migration can build it
 * beside the old one. `kind` has no CHECK, so a tool that adds one need not
 * rebuild the table; `load` leaves out a kind it does not know.
 */
const itemsTable = (name: string): string => `
CREATE TABLE ${name} (
  project TEXT NOT NULL REFERENCES projects(root),
  tracker TEXT NOT NULL DEFAULT '',
  id TEXT NOT NULL,
  ledger_session TEXT NOT NULL,
  kind TEXT NOT NULL,
  title TEXT NOT NULL,
  status TEXT NOT NULL,
  url TEXT,
  options TEXT NOT NULL DEFAULT '[]',
  resolution TEXT,
  source TEXT NOT NULL,
  promoted_to TEXT,
  session_id TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  settled_at TEXT,
  reported_at TEXT,
  checked_at TEXT,
  PRIMARY KEY (project, tracker, id),
  FOREIGN KEY (project, ledger_session) REFERENCES sessions(project, id)
);
`

/**
 * `events` as this schema has it, under `name` as {@link itemsTable} is. A
 * topic's or ledger session's event leaves `tracker` empty, as a decision's
 * does; `actor` has no CHECK, for the reason `kind` has none.
 */
const eventsTable = (name: string): string => `
CREATE TABLE ${name} (
  seq INTEGER PRIMARY KEY,
  project TEXT NOT NULL,
  tracker TEXT NOT NULL DEFAULT '',
  item_id TEXT NOT NULL,
  title TEXT NOT NULL,
  session_id TEXT NOT NULL,
  at TEXT NOT NULL,
  actor TEXT NOT NULL,
  action TEXT NOT NULL,
  detail TEXT,
  delivered INTEGER NOT NULL DEFAULT 0
);
`

/** The index `takeNotes` finds a session's waiting events by. */
const EVENTS_INDEX = 'CREATE INDEX events_waiting ON events (session_id, delivered);'

/** The one-row table saying which tools can use the database; see {@link OLDEST_READER}. */
const COMPATIBILITY = `
CREATE TABLE compatibility (oldest_reader INTEGER NOT NULL);
INSERT INTO compatibility (oldest_reader) VALUES (${OLDEST_READER});
`

/**
 * What the fifth schema added: the answers of a batch, apart from the events so
 * that nothing an agent reads, and no older tool, comes upon them, and the
 * one switch. By the index what was done to one item is found without reading
 * the whole log. An answer given in the pane is marked so, since it goes with
 * the pane's chat ({@link readdress}). The ledger's program makes the same tables, by the same text.
 */
const BATCH_TABLES = `
CREATE TABLE held_answers (
  project TEXT NOT NULL,
  tracker TEXT NOT NULL DEFAULT '',
  item_id TEXT NOT NULL,
  receiver TEXT NOT NULL,
  action TEXT NOT NULL,
  detail TEXT NOT NULL,
  is_from_pane INTEGER NOT NULL,
  title TEXT NOT NULL,
  options TEXT NOT NULL,
  after_seq INTEGER NOT NULL,
  at TEXT NOT NULL,
  PRIMARY KEY (project, tracker, item_id)
);
CREATE TABLE batch (is_on INTEGER NOT NULL);
INSERT INTO batch (is_on) VALUES (0);
ALTER TABLE events ADD COLUMN is_from_pane INTEGER NOT NULL DEFAULT 0;
CREATE INDEX events_of ON events (project, tracker, item_id);
`

/**
 * What the sixth schema added: the questions the person puts down for the
 * agent. They are no `items`, since tools from before them take every item
 * that is no decision for a ticket, and delete old events, by which an answer
 * would be lost and its question wait again. A question names its topic by no
 * reference, which would keep such a tool from deleting the topic.
 *
 * `question_words` has all that was said on one, by `place` from 1 on.
 * `answered` is the last place that needs no answer any more, `seen` the last
 * the person has opened, and `told` the last that the chat `told_to` was
 * given. The ledger's program makes the same tables, by the same text.
 */
const QUESTION_TABLES = `
CREATE TABLE questions (
  project TEXT NOT NULL,
  id TEXT NOT NULL,
  topic TEXT,
  is_urgent INTEGER NOT NULL,
  bead TEXT,
  plan_row TEXT,
  answered INTEGER NOT NULL DEFAULT 0,
  seen INTEGER NOT NULL DEFAULT 0,
  told INTEGER NOT NULL DEFAULT 0,
  told_to TEXT,
  created_at TEXT NOT NULL,
  closed_at TEXT,
  PRIMARY KEY (project, id)
);
CREATE TABLE question_words (
  project TEXT NOT NULL,
  question TEXT NOT NULL,
  place INTEGER NOT NULL,
  who TEXT NOT NULL,
  words TEXT NOT NULL,
  is_asking INTEGER NOT NULL DEFAULT 0,
  at TEXT NOT NULL,
  PRIMARY KEY (project, question, place),
  FOREIGN KEY (project, question) REFERENCES questions(project, id)
    ON DELETE CASCADE
);
`

/**
 * What the seventh schema added: until when the last message of a question is
 * held back from every chat, as the person is changing it. A tool from before
 * does not know of that and may give it to its chat, by which the person can
 * change it no more, but loses nothing.
 */
const HOLDING = `
ALTER TABLE questions ADD COLUMN held_until TEXT;
`

/**
 * What the eighth schema added: the Claude chat that the person wrote a
 * question to, null where it goes by its topic. Only foreman's view puts it
 * down. A tool from before does not know of that and gives it by the topic.
 */
const RECEIVER = `
ALTER TABLE questions ADD COLUMN chat TEXT;
`

/**
 * Every table, for a database new to this module. `projects` names each
 * project once; `items` holds both kinds, a ticket's row caching what its
 * tracker last said of it; `events` records every change with who made it, and
 * the person's changes wait there, undelivered, until the Claude Code
 * session they were made in tells Claude of them.
 */
const SCHEMA = `
CREATE TABLE projects (
  root TEXT PRIMARY KEY,
  remote TEXT,
  first_seen TEXT NOT NULL
);
${TIER_TABLES}
${itemsTable('items')}
${eventsTable('events')}
${EVENTS_INDEX}
${COMPATIBILITY}
${BATCH_TABLES}
${QUESTION_TABLES}
${HOLDING}${RECEIVER}
`

/**
 * What the session of an agent other than Claude begins with, where a Claude
 * Code session's ID would stand: the ledger's MCP server follows it with the
 * ID of the first ledger session it made for the chat.
 */
export const OTHER_AGENT = 'mcp:'

/** Who made a change: Claude, the person in the pane, or a tracker whose own output reported it. */
export type Actor = 'agent' | 'person' | 'tracker'

/**
 * What a change did. The first eleven are done to items; the rest to
 * topics and ledger sessions, whose event names the topic's or session's
 * ID in place of an item's.
 */
export type Action =
  | 'opened'
  | 'edited'
  | 'answered'
  | 'replied'
  | 'resolved'
  | 'dropped'
  | 'reopened'
  | 'promoted'
  | 'tracked'
  | 'untracked'
  | 'refreshed'
  | 'created'
  | 'renamed'
  | 'attached'
  | 'merged'
  | 'archived'
  | 'unarchived'
  | 'continued'
  | 'cleared'
  | 'moved'

/**
 * A change the person made in the pane that Claude has not yet been told
 * of. `title` is copied in at the time, since an untracked item's row is
 * gone by the time the note is composed.
 */
export type Note = {
  // The tracker of the ticket `itemId` names; empty for anything else.
  tracker: string
  // An item's, topic's or ledger session's ID.
  itemId: string
  title: string
  action: Action
  // The resolution, the reason, the bead a decision was promoted to, the
  // topic a session was attached to, merged into or renamed to, or the
  // ledger session an item was moved to, with its topic.
  detail: string | null
}

/**
 * What a tracker says of one ticket now. `title` null leaves the title as
 * it was. `status` is the tracker's word, or `gone` for a ticket it no
 * longer finds; `isOpen` says whether that word counts as outstanding, which
 * only whoever knows the tracker can tell.
 */
export type TicketState = { id: string; title: string | null; status: string; isOpen: boolean }

/** Everything the pane draws from: every project's items, questions, topics and ledger sessions, and the batch, which is one for all. */
export type Ledger = { items: Item[]; questions: Question[]; topics: Topic[]; sessions: LedgerSession[]; batch: Batch }

/** The database cannot be used: the program did not run, or a script failed. */
export class LedgerDbError extends Error {
  override name = 'LedgerDbError'
}

/**
 * A value as JSON, a NUL character in any string become U+FFFD: SQLite's
 * JSON functions end text at a NUL, so the rest of the string would otherwise
 * be cut off unseen.
 */
const json = (value: unknown): string =>
  JSON.stringify(value, (_key, v: unknown) => (typeof v === 'string' ? v.replaceAll('\u0000', '�') : v))

/**
 * A value as one SQL string literal holding its JSON ({@link json}): single
 * quotes doubled, which is the whole of SQLite's string-literal escaping.
 */
export const literal = (value: unknown): string => `'${json(value).replaceAll("'", "''")}'`

/**
 * The SQL condition matching the one item an {@link ItemKey} names, its key
 * read from the literal `v`; `table` is the alias of `items` in a join. An
 * ID alone never names an item: two trackers may each have it.
 */
const isItem = (v: string, table = 'items'): string =>
  `${table}.project = json_extract(${v}, '$.project') AND ${table}.tracker = json_extract(${v}, '$.tracker')
  AND ${table}.id = json_extract(${v}, '$.id')`

/** Whether a script failed on a primary key or unique index, which a fresh ID or a re-read answers. */
const isUniqueFailure = (error: unknown): boolean =>
  error instanceof LedgerDbError && error.message.includes('UNIQUE constraint failed')

/** The database's schema version, 0 for a file no version of this module has written. */
async function schemaVersion(run: Runner): Promise<number> {
  return Number((await run('PRAGMA user_version;'))[0]?.user_version ?? 0)
}

/** A database file as a whole, for judging it (`backups.ts`). */
export type LedgerFile = {
  /** Whether SQLite finds nothing wrong with it. */
  isSound: () => Promise<boolean>
  /** Its schema's version. */
  version: () => Promise<number>
  /** When the oldest project, topic or ledger session in it was first recorded (ISO 8601); null when it has none. */
  oldestRecord: () => Promise<string | null>
}

/** The {@link LedgerFile} a runner works on. */
export const ledgerFile = (run: Runner): LedgerFile => ({
  isSound: async () => (await run('PRAGMA integrity_check;'))[0]?.integrity_check === 'ok',
  version: () => schemaVersion(run),
  oldestRecord: async () =>
    textOrNull(
      (await run(`SELECT MIN(at) AS oldest FROM (
  SELECT first_seen AS at FROM projects UNION ALL SELECT created_at FROM topics UNION ALL SELECT created_at FROM sessions);`))[0]?.oldest,
    ),
})

/**
 * Prepares the database: WAL mode, so readers never wait on a writer, then
 * the tables, when the file is new, or each migration in turn from the
 * schema it has. One a newer tool wrote is used as it is when it says this
 * version can ({@link assertReadable}).
 *
 * `beforeUpgrade` is given the version of a ledger about to be migrated, to
 * copy it. When it rejects, nothing is migrated, as there would be no way
 * back, unless another session has migrated it in the meantime. One taken
 * only part of the way, as an older plugin does, is copied as it then is.
 *
 * Two sessions starting at once may both find the file new or old. The
 * second to take the write lock fails on a table or column the first
 * created; that failure is harmless once the version has moved on, and the
 * second carries on from there.
 */
export async function open(run: Runner, beforeUpgrade: (version: number) => Promise<void> = async () => {}): Promise<void> {
  await run('PRAGMA journal_mode = WAL;')
  let version = await schemaVersion(run)
  let isCopied = false
  while (!isCopied && version > 0 && version < SCHEMA_VERSION) {
    try {
      await beforeUpgrade(version)
      isCopied = true
    } catch (error) {
      const reached = await schemaVersion(run)
      if (reached === version) {
        const reason = error instanceof Error ? error.message : String(error)
        throw new LedgerDbError(`the ledger was not upgraded, since it could not be copied first: ${reason}`)
      }
      version = reached
    }
  }
  while (version < SCHEMA_VERSION) {
    let failure: unknown = null
    try {
      await migrateFrom(run, version)
    } catch (error) {
      failure = error
    }
    const reached = await schemaVersion(run)
    // Without this, a database that takes a step and does not show it would be migrated forever.
    if (reached === version) throw failure ?? new LedgerDbError(`the database stayed at schema ${version} when migrated`)
    version = reached
  }
  if (version > SCHEMA_VERSION) await assertReadable(run, version)
}

/**
 * Refuses a database of the newer schema `version` unless its
 * `compatibility` table says tools of this one can still use it.
 */
async function assertReadable(run: Runner, version: number): Promise<void> {
  const isRecorded = (await run("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'compatibility';")).length > 0
  const oldest = isRecorded ? (await run('SELECT oldest_reader FROM compatibility;'))[0]?.oldest_reader : undefined
  if (typeof oldest !== 'number' || oldest > SCHEMA_VERSION) {
    throw new LedgerDbError(`the database has schema ${version}; this plugin reads ${SCHEMA_VERSION}`)
  }
}

/** Takes a database one step on from schema `version`, in one transaction that ends by setting the version reached. */
async function migrateFrom(run: Runner, version: number): Promise<void> {
  switch (version) {
    case 0:
      await run(`BEGIN IMMEDIATE;${SCHEMA}PRAGMA user_version = ${SCHEMA_VERSION};COMMIT;`)
      return
    case 1:
      await migrateFromFirst(run)
      return
    case 2:
      // Sessions from before have no opening prompt on record, and must not
      // take the next prompt written into them as one: '' marks them so.
      await run(`BEGIN IMMEDIATE;
ALTER TABLE sessions ADD COLUMN first_prompt TEXT;
UPDATE sessions SET first_prompt = '';
PRAGMA user_version = 3;
COMMIT;`)
      return
    case 3:
      await migrateFromThird(run)
      return
    case 4:
      await run(`BEGIN IMMEDIATE;${BATCH_TABLES}PRAGMA user_version = 5;COMMIT;`)
      return
    case 5:
      await run(`BEGIN IMMEDIATE;${QUESTION_TABLES}PRAGMA user_version = 6;COMMIT;`)
      return
    case 6:
      await run(`BEGIN IMMEDIATE;${HOLDING}PRAGMA user_version = 7;COMMIT;`)
      return
    case 7:
      await run(`BEGIN IMMEDIATE;${RECEIVER}PRAGMA user_version = 8;COMMIT;`)
      return
    default:
      throw new LedgerDbError(`the database has schema ${version}, which no version of this plugin wrote`)
  }
}

/**
 * Moves a database of the first schema, which had no tiers, to the third.
 * Each Claude Code session that recorded items becomes a ledger session of
 * its own, in no topic and named for the day (UTC) of its first item, already
 * asked about a topic so the question is not put for a session long over;
 * its items are filed under it and the session is linked to it.
 */
async function migrateFromFirst(run: Runner): Promise<void> {
  const found = await run(`SELECT project, session_id, MIN(created_at) AS first FROM items GROUP BY project, session_id;`)
  const taken = new Set<string>()
  const sessions = found.map(row => {
    const project = String(row.project)
    let id = shortId('S')
    while (taken.has(`${project}\n${id}`)) id = shortId('S')
    taken.add(`${project}\n${id}`)
    const first = String(row.first)

    return { project, id, claudeSession: String(row.session_id), name: `Before topics · ${first.slice(0, 10)}`, first }
  })
  const v = literal({ sessions })
  await run(`BEGIN IMMEDIATE;
${TIER_TABLES}
INSERT INTO sessions (project, id, topic, name, name_source, topic_asked_at, created_at, updated_at)
SELECT json_extract(s.value, '$.project'), json_extract(s.value, '$.id'), NULL, json_extract(s.value, '$.name'),
  'prompt', json_extract(s.value, '$.first'), json_extract(s.value, '$.first'), json_extract(s.value, '$.first')
FROM json_each(json_extract(${v}, '$.sessions')) AS s;
INSERT INTO session_links (claude_session, project, ledger_session, linked_at)
SELECT json_extract(s.value, '$.claudeSession'), json_extract(s.value, '$.project'), json_extract(s.value, '$.id'),
  json_extract(s.value, '$.first')
FROM json_each(json_extract(${v}, '$.sessions')) AS s;
${TIERED_ITEMS}
INSERT INTO items_tiered (project, id, ledger_session, kind, title, status, options, resolution, source,
  promoted_to, session_id, created_at, updated_at, settled_at)
SELECT i.project, i.id, l.ledger_session, i.kind, i.title, i.status, i.options, i.resolution, i.source,
  i.promoted_to, i.session_id, i.created_at, i.updated_at, i.settled_at
FROM items AS i JOIN session_links AS l ON l.project = i.project AND l.claude_session = i.session_id;
DROP TABLE items;
ALTER TABLE items_tiered RENAME TO items;
PRAGMA user_version = 3;
COMMIT;`)
}

/** Matches the ID of a decision, a topic or a ledger session, as {@link shortId} makes them. */
const SHORT_ID_GLOB = '[DTS]-[0-9A-Z][0-9A-Z][0-9A-Z][0-9A-Z]'

/**
 * Moves a database of the third schema, whose one tracker was `bd`, to the
 * fourth, copying every row: a bead becomes a ticket of `bd`'s, its status
 * reported when its row last changed. `settled_at` is brought into line
 * with the status, which until now was what said whether an item was
 * outstanding.
 *
 * An event names only an ID, and an untracked bead's outlives its row, so
 * one naming neither an item, the project, nor a short ID is a bead's.
 */
async function migrateFromThird(run: Runner): Promise<void> {
  await run(`BEGIN IMMEDIATE;
${COMPATIBILITY}
${itemsTable('items_tracked')}
INSERT INTO items_tracked (project, tracker, id, ledger_session, kind, title, status, options, resolution, source,
  promoted_to, session_id, created_at, updated_at, settled_at, reported_at)
SELECT project, CASE kind WHEN 'bead' THEN '${BD}' ELSE '' END, id, ledger_session,
  CASE kind WHEN 'bead' THEN 'ticket' ELSE kind END, title, status, options, resolution, source,
  promoted_to, session_id, created_at, updated_at,
  CASE WHEN (kind = 'bead' AND status IN ('closed', 'gone')) OR (kind = 'decision' AND status <> 'open')
    THEN COALESCE(settled_at, updated_at) END,
  CASE kind WHEN 'bead' THEN updated_at END
FROM items;
${eventsTable('events_tracked')}
INSERT INTO events_tracked (seq, project, tracker, item_id, title, session_id, at, actor, action, detail, delivered)
SELECT e.seq, e.project,
  CASE
    WHEN EXISTS (SELECT 1 FROM items AS i WHERE i.project = e.project AND i.id = e.item_id AND i.kind = 'bead') THEN '${BD}'
    WHEN e.item_id = e.project OR e.item_id GLOB '${SHORT_ID_GLOB}' THEN ''
    ELSE '${BD}'
  END,
  e.item_id, e.title, e.session_id, e.at, CASE e.actor WHEN 'bd' THEN 'tracker' ELSE e.actor END, e.action, e.detail,
  e.delivered
FROM events AS e;
DROP TABLE items;
ALTER TABLE items_tracked RENAME TO items;
DROP TABLE events;
ALTER TABLE events_tracked RENAME TO events;
${EVENTS_INDEX}
PRAGMA user_version = 4;
COMMIT;`)
}

/** Records the project, or refreshes its origin URL when one is now known. */
export async function ensureProject(run: Runner, root: string, remote: string | null, now: string): Promise<void> {
  const v = literal({ root, remote, now })
  await run(`INSERT INTO projects (root, remote, first_seen)
VALUES (json_extract(${v}, '$.root'), json_extract(${v}, '$.remote'), json_extract(${v}, '$.now'))
ON CONFLICT (root) DO UPDATE SET remote = COALESCE(excluded.remote, projects.remote);`)
}

/**
 * The `seq` of the answer that stands for the row of `items` in the query
 * around it: the latest the person gave while the decision is open, unless its
 * wording was edited or it was reopened since. An edit changed the question,
 * and a reopening put aside what the decision was settled with.
 */
const STANDING_ANSWER = `SELECT MAX(e.seq) FROM events AS e
    WHERE items.kind = 'decision' AND items.status = 'open'
      AND e.project = items.project AND e.tracker = items.tracker AND e.item_id = items.id
      AND e.action IN ('answered', 'replied')
      AND e.seq > COALESCE((SELECT MAX(x.seq) FROM events AS x
        WHERE x.project = items.project AND x.tracker = items.tracker AND x.item_id = items.id
          AND x.action IN ('edited', 'reopened')), 0)`

/** Whether the row of `held_answers` is of the row of `items` around it. */
const HELD_FOR = `held_answers.project = items.project AND held_answers.tracker = items.tracker AND held_answers.item_id = items.id`

/**
 * Whether such an answer would still be sent: its decision is open, and
 * nothing was done to that since it was given. Both the place in the log and
 * the time are looked at, since the number of a deleted last event is given
 * anew. The wording is compared too, since {@link prune} deletes events in
 * time. A later answer comes of a tool too old to know the batch.
 */
const HOLDS = `items.kind = 'decision' AND items.status = 'open'
    AND items.title = held_answers.title AND items.options = held_answers.options AND NOT EXISTS (SELECT 1 FROM events AS x
    WHERE x.project = items.project AND x.tracker = items.tracker AND x.item_id = items.id
      AND x.action IN ('edited', 'reopened', 'resolved', 'dropped', 'answered', 'replied')
      AND (x.seq > held_answers.after_seq OR x.at > held_answers.at))`

/** Whether answers are held. */
const IS_ON = `EXISTS (SELECT 1 FROM batch WHERE is_on = 1)`

/**
 * The set a row of `items` is in: all that one chat raised. A Claude Code
 * session's ID is its own in every project, another agent's only in one.
 */
const SET = `CASE WHEN items.session_id LIKE '${OTHER_AGENT}%' THEN items.project || char(10) || items.session_id ELSE items.session_id END`

/** The sets with an open decision that has no answer, held or sent, that stands. */
const INCOMPLETE = `SELECT ${SET} FROM items
    WHERE items.kind = 'decision' AND items.status = 'open' AND (${STANDING_ANSWER}) IS NULL
      AND NOT EXISTS (SELECT 1 FROM held_answers WHERE ${HELD_FOR} AND ${HOLDS})`

/**
 * Statements that send the answers held that stand and that `chosen` picks,
 * in the order they were given: each becomes the event an answer is, waiting
 * for a Claude Code session and delivered for another agent, which asks for
 * its own. `now` is SQL. The table `going`, one row for each, goes with the
 * connection when the script ends.
 */
const sending = (chosen: string, now: string): string => `CREATE TEMP TABLE going AS
SELECT held_answers.rowid AS held FROM held_answers JOIN items ON ${HELD_FOR} WHERE ${HOLDS} AND (${chosen});
INSERT INTO events (project, tracker, item_id, title, session_id, at, actor, action, detail, delivered, is_from_pane)
SELECT items.project, items.tracker, items.id, items.title, held_answers.receiver, ${now}, 'person', held_answers.action,
  held_answers.detail, held_answers.receiver LIKE '${OTHER_AGENT}%', held_answers.is_from_pane
FROM going JOIN held_answers ON held_answers.rowid = going.held JOIN items ON ${HELD_FOR}
ORDER BY going.held;
DELETE FROM held_answers WHERE rowid IN (SELECT held FROM going);`

/**
 * Picks for {@link sending} each set of an agent's other than Claude in which
 * nothing is unanswered. A Claude Code session may be about to ask more, which
 * only the plugin in it can tell ({@link sendComplete}).
 */
const OTHERS_COMPLETE = `items.session_id LIKE '${OTHER_AGENT}%' AND ${SET} NOT IN (${INCOMPLETE})`

/** Lets go of the answers held to what is no open decision any more, or is not in the ledger. */
const FORGET_SETTLED = `DELETE FROM held_answers WHERE NOT EXISTS (
  SELECT 1 FROM items WHERE ${HELD_FOR} AND items.kind = 'decision' AND items.status = 'open');`

/** The last place of what was said on the row of `questions` around it. */
const LAST_WORDS = `(SELECT MAX(w.place) FROM question_words AS w
    WHERE w.project = questions.project AND w.question = questions.id)`

/** Whether the row of `questions` around it waits for the agent: the person said something that has no answer yet. */
const QUESTION_WAITS = `(questions.closed_at IS NULL AND EXISTS (SELECT 1 FROM question_words AS w
    WHERE w.project = questions.project AND w.question = questions.id AND w.who = 'person' AND w.place > questions.answered))`

/** Whether something of the agent's is there that the person has not opened. */
const QUESTION_IS_NEW = `EXISTS (SELECT 1 FROM question_words AS w
    WHERE w.project = questions.project AND w.question = questions.id AND w.who = 'agent' AND w.place > questions.seen)`

/** Whether the last message of the row of `questions` around it is held back. */
const QUESTION_IS_HELD = `COALESCE(questions.held_until > strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), 0)`

/**
 * Whether the last message on the row of `questions` around it is the one that
 * `v` holds as `before`, the person's, and was given to no agent yet, so that
 * they can change it.
 */
const isChangeable = (v: string): string => `questions.closed_at IS NULL AND EXISTS (SELECT 1 FROM question_words AS w
    WHERE w.project = questions.project AND w.question = questions.id AND w.who = 'person' AND w.words = json_extract(${v}, '$.before')
    AND w.place > MAX(questions.told, questions.answered) AND NOT EXISTS (SELECT 1 FROM question_words AS later
      WHERE later.project = w.project AND later.question = w.question AND later.place > w.place))`

/**
 * Every question for which `where` holds, with all that was said on it,
 * newest first, as one JSON text. One whose topic is gone is in none.
 */
const questionsWhere = (where: string): string => `SELECT json_group_array(json(one)) FROM (SELECT json_object('project', project, 'id', id,
    'topic', (SELECT topics.id FROM topics WHERE topics.project = questions.project AND topics.id = questions.topic),
    'chat', chat, 'isUrgent', is_urgent, 'waits', ${QUESTION_WAITS}, 'isNew', ${QUESTION_IS_NEW}, 'bead', bead, 'planRow', plan_row,
    'toldTo', told_to, 'told', told, 'isTold', told >= ${LAST_WORDS}, 'isHeld', ${QUESTION_IS_HELD}, 'createdAt', created_at, 'closedAt', closed_at,
    'said', json((SELECT json_group_array(json_object('who', who, 'words', words, 'isAsking', is_asking, 'at', at)) FROM (
      SELECT who, words, is_asking, at FROM question_words AS w
      WHERE w.project = questions.project AND w.question = questions.id ORDER BY w.place)))) AS one
  FROM questions WHERE ${where} ORDER BY created_at DESC, id)`

/**
 * Every project's items, topics and ledger sessions, and the batch: a script for each, since
 * each prints the rows of one statement. The questions come with the batch, as
 * one text, since a script more is a process more at every look. Items come newest first, topics
 * by name, ledger sessions newest first. An item of a kind a newer tool
 * added is left out, since read as either kind here it would be acted on
 * as one.
 */
export async function load(run: Runner): Promise<Ledger> {
  const items = (await run(`SELECT project, tracker, id, ledger_session, kind, title, status, url, options, resolution, source, promoted_to,
  session_id, created_at, updated_at, settled_at, reported_at, checked_at,
  (SELECT json_object('action', a.action, 'detail', a.detail, 'at', a.at) FROM events AS a
    WHERE a.seq = (${STANDING_ANSWER})) AS answer,
  (SELECT json_object('action', held_answers.action, 'detail', held_answers.detail, 'at', held_answers.at, 'stands', ${HOLDS})
    FROM held_answers WHERE ${HELD_FOR}) AS held,
  CASE WHEN kind = 'decision' THEN (
    SELECT MAX(e.at) FROM events AS e
    WHERE e.project = items.project AND e.tracker = items.tracker AND e.item_id = items.id AND e.action = 'edited'
  ) END AS edited_at
FROM items
WHERE kind IN ('decision', 'ticket')
ORDER BY created_at DESC, id;`)).map(toItem)
  const topics = (await run(`SELECT project, id, name, archived_at, created_at, updated_at FROM topics
ORDER BY name COLLATE NOCASE, id;`)).map(toTopic)
  const sessions = (await run(`SELECT project, id, topic, name, name_source, topic_asked_at, first_prompt, created_at, updated_at FROM sessions
ORDER BY created_at DESC, id;`)).map(toSession)
  const [batch] = await run(`SELECT ${IS_ON} AS is_on, (SELECT COUNT(*) FROM held_answers JOIN items ON ${HELD_FOR} WHERE ${HOLDS}) AS held,
  (${questionsWhere('1')}) AS questions;`)
  const questions = (JSON.parse(String(batch?.questions ?? '[]')) as Record<string, unknown>[]).map(toQuestion)

  return { items, questions, topics, sessions, batch: { isOn: Number(batch?.is_on ?? 0) === 1, held: Number(batch?.held ?? 0) } }
}

/**
 * The `answer` column `load` builds from the latest `answered` or
 * `replied` event, as JSON: the event's action says which the detail is,
 * the option pressed or the reply's text.
 */
function toAnswer(json: string): Answer {
  const parsed = JSON.parse(json) as { action: 'answered' | 'replied'; detail: string | null; at: string }
  const detail = parsed.detail ?? ''

  return parsed.action === 'answered'
    ? { kind: 'option', option: detail, at: parsed.at }
    : { kind: 'reply', text: detail, at: parsed.at }
}

/** A nullable text column as a string or null. */
const textOrNull = (value: unknown): string | null => (value === null || value === undefined ? null : String(value))

/** A row of `items` as the pane's {@link Item}. */
function toItem(row: Record<string, unknown>): Item {
  const common = {
    project: String(row.project),
    tracker: String(row.tracker),
    id: String(row.id),
    ledgerSession: String(row.ledger_session),
    title: String(row.title),
    source: String(row.source) as Source,
    sessionId: String(row.session_id),
    createdAt: String(row.created_at),
    updatedAt: String(row.updated_at),
    settledAt: textOrNull(row.settled_at),
  }
  if (row.kind === 'ticket') {
    return {
      ...common,
      kind: 'ticket',
      status: String(row.status),
      url: textOrNull(row.url),
      reportedAt: String(row.reported_at),
      checkedAt: textOrNull(row.checked_at),
    } satisfies TicketItem
  }

  return {
    ...common,
    kind: 'decision',
    status: String(row.status) as DecisionStatus,
    options: JSON.parse(String(row.options)) as string[],
    resolution: textOrNull(row.resolution),
    promotedTo: textOrNull(row.promoted_to),
    answer: row.answer === null || row.answer === undefined ? null : toAnswer(String(row.answer)),
    held:
      row.held === null || row.held === undefined
        ? null
        : { ...toAnswer(String(row.held)), stands: (JSON.parse(String(row.held)) as { stands: number }).stands === 1 },
    editedAt: textOrNull(row.edited_at),
  } satisfies DecisionItem
}

/** One of {@link questionsWhere} as a {@link Question}: SQLite's JSON has numbers for true and false. */
const toQuestion = (row: Record<string, unknown>): Question => ({
  project: String(row.project),
  id: String(row.id),
  topic: textOrNull(row.topic),
  chat: textOrNull(row.chat),
  said: (row.said as Record<string, unknown>[]).map(
    (one): QuestionWords => ({
      who: one.who === 'person' ? 'person' : 'agent',
      words: String(one.words),
      isAsking: one.isAsking === 1,
      at: String(one.at),
    }),
  ),
  isUrgent: row.isUrgent === 1,
  waits: row.waits === 1,
  isNew: row.isNew === 1,
  bead: textOrNull(row.bead),
  planRow: textOrNull(row.planRow),
  toldTo: textOrNull(row.toldTo),
  told: Number(row.told),
  isTold: row.isTold === 1,
  isHeld: row.isHeld === 1,
  createdAt: String(row.createdAt),
  closedAt: textOrNull(row.closedAt),
})

/** A row of `topics` as a {@link Topic}. */
const toTopic = (row: Record<string, unknown>): Topic => ({
  project: String(row.project),
  id: String(row.id),
  name: String(row.name),
  archivedAt: textOrNull(row.archived_at),
  createdAt: String(row.created_at),
  updatedAt: String(row.updated_at),
})

/** A row of `sessions` as a {@link LedgerSession}. */
const toSession = (row: Record<string, unknown>): LedgerSession => ({
  project: String(row.project),
  id: String(row.id),
  topic: textOrNull(row.topic),
  name: String(row.name),
  nameSource: String(row.name_source) as NameSource,
  topicAskedAt: textOrNull(row.topic_asked_at),
  firstPrompt: textOrNull(row.first_prompt),
  createdAt: String(row.created_at),
  updatedAt: String(row.updated_at),
})

/**
 * The SQL that records one event; written into the same transaction as its
 * change. `key` names an item, or a topic or ledger session for a change
 * to one of those, whose tracker is empty; the statements that write such
 * an event themselves leave the column to its default.
 */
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
  return `INSERT INTO events (project, tracker, item_id, title, session_id, at, actor, action, detail)
VALUES (json_extract(${v}, '$.project'), json_extract(${v}, '$.tracker'), json_extract(${v}, '$.id'), json_extract(${v}, '$.title'),
  json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'), json_extract(${v}, '$.actor'),
  json_extract(${v}, '$.action'), json_extract(${v}, '$.detail'));`
}

/** Four characters of Crockford's base32, which leaves out I, L, O and U. */
const ALPHABET = '0123456789ABCDEFGHJKMNPQRSTVWXYZ'

/**
 * A fresh short ID, a one-letter prefix and four base32 characters: `D-`
 * for a decision, `T-` for a topic, `S-` for a ledger session, `Q-` for a
 * question. Short enough
 * to type, and with about a million values, unlikely to collide within one
 * project; each writer draws again when one does.
 */
export const shortId = (prefix: 'D' | 'T' | 'S' | 'Q', random: () => number = Math.random): string =>
  `${prefix}-${Array.from({ length: 4 }, () => ALPHABET[Math.floor(random() * ALPHABET.length)]).join('')}`

/** A fresh decision ID; see {@link shortId}. */
export const decisionId = (random: () => number = Math.random): string => shortId('D', random)

/**
 * Runs `write` with fresh IDs until one is not taken, a few times over:
 * the primary key refuses a taken ID, and the refusal draws another.
 */
async function withFreshId<T>(prefix: 'D' | 'T' | 'S' | 'Q', write: (id: string) => Promise<T>): Promise<T> {
  for (let attempt = 0; ; attempt += 1) {
    try {
      return await write(shortId(prefix))
    } catch (error) {
      if (!isUniqueFailure(error) || attempt === 4) throw error
    }
  }
}

/** What linking a Claude Code session takes. */
export type NewLink = {
  project: string
  claudeSession: string
  // The new ledger session's name, used only when there is no link yet.
  name: string
  // The new ledger session's topic; null for Unsorted.
  topic: string | null
  // When the person was asked for one, if they were before this session began.
  topicAskedAt: string | null
}

/** Whether a Claude Code session has a ledger session in a project. */
export async function isLinked(run: Runner, project: string, claudeSession: string): Promise<boolean> {
  const v = literal({ project, claudeSession })
  const found = await run(`SELECT 1 AS linked FROM session_links
WHERE project = json_extract(${v}, '$.project') AND claude_session = json_extract(${v}, '$.claudeSession');`)

  return found.length > 0
}

/**
 * Where the work of earlier Claude Code sessions in a project was filed, for
 * one that carries it on: the topic, and when the person was asked for it, of
 * whichever linked last. Null when none of them is in the project. A topic
 * archived since is no place for new work, so the person is asked again.
 */
export async function carriedTopic(
  run: Runner,
  project: string,
  claudeSessions: readonly string[],
): Promise<Pick<NewLink, 'topic' | 'topicAskedAt'> | null> {
  const v = literal({ project, claudeSessions })
  const [found] = await run(`SELECT 1 AS carried, CASE WHEN t.archived_at IS NULL THEN s.topic END AS topic,
  CASE WHEN t.archived_at IS NULL THEN s.topic_asked_at END AS asked
FROM session_links AS l
JOIN sessions AS s ON s.project = l.project AND s.id = l.ledger_session
LEFT JOIN topics AS t ON t.project = s.project AND t.id = s.topic
WHERE l.project = json_extract(${v}, '$.project')
  AND l.claude_session IN (SELECT value FROM json_each(json_extract(${v}, '$.claudeSessions')))
ORDER BY l.linked_at DESC LIMIT 1;`)

  return found === undefined ? null : { topic: textOrNull(found.topic), topicAskedAt: textOrNull(found.asked) }
}

/**
 * The ledger session a Claude Code session writes to, made and linked when
 * it has none: a resumed session finds the one it had, a new one gets a
 * ledger session of its own. Two calls racing for one session both answer
 * the ledger session the first linked.
 */
export async function linkSession(run: Runner, link: NewLink, now: string): Promise<string> {
  return withFreshId('S', async id => {
    const v = literal({ ...link, id, now })
    const linked = `SELECT 1 FROM session_links
  WHERE claude_session = json_extract(${v}, '$.claudeSession') AND project = json_extract(${v}, '$.project')`
    const found = await run(`BEGIN IMMEDIATE;
INSERT INTO sessions (project, id, topic, name, name_source, topic_asked_at, created_at, updated_at)
SELECT json_extract(${v}, '$.project'), json_extract(${v}, '$.id'), json_extract(${v}, '$.topic'),
  json_extract(${v}, '$.name'), 'date', json_extract(${v}, '$.topicAskedAt'), json_extract(${v}, '$.now'), json_extract(${v}, '$.now')
WHERE NOT EXISTS (${linked});
INSERT INTO session_links (claude_session, project, ledger_session, linked_at)
SELECT json_extract(${v}, '$.claudeSession'), json_extract(${v}, '$.project'), json_extract(${v}, '$.id'),
  json_extract(${v}, '$.now')
WHERE NOT EXISTS (${linked});
COMMIT;
SELECT ledger_session FROM session_links
WHERE claude_session = json_extract(${v}, '$.claudeSession') AND project = json_extract(${v}, '$.project');`)
    const ledgerSession = found[0]?.ledger_session
    if (ledgerSession === undefined) throw new LedgerDbError('the session link was not written')

    return String(ledgerSession)
  })
}

/**
 * Keeps a ledger session's opening prompt, whole: only the first is kept,
 * so a later prompt, or a second Claude Code session continuing it, leaves
 * it as it is. The session's name is not taken from it; the pane shows the
 * prompt itself, collapsed until expanded.
 */
export async function keepFirstPrompt(run: Runner, key: SessionKey, prompt: string, now: string): Promise<void> {
  const v = literal({ ...key, prompt, now })
  await run(`UPDATE sessions SET first_prompt = json_extract(${v}, '$.prompt'), updated_at = json_extract(${v}, '$.now')
WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.session') AND first_prompt IS NULL;`)
}

/** Records that the topic question was put, so it is not put again for this ledger session. */
export async function markTopicAsked(run: Runner, key: SessionKey, now: string): Promise<void> {
  const v = literal({ ...key, now })
  await run(`UPDATE sessions SET topic_asked_at = COALESCE(topic_asked_at, json_extract(${v}, '$.now'))
WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.session');`)
}

/**
 * The topic of `name` in the project, made when there is none. Names are
 * compared without regard to case, so `Parser` finds `parser`. The
 * creation is the person's, and waits as a {@link Note}.
 *
 * @returns The topic's ID, and whether this call made it.
 */
export async function findOrCreateTopic(
  run: Runner,
  project: string,
  name: string,
  sessionId: string,
  now: string,
): Promise<{ id: string; isNew: boolean }> {
  return withFreshId('T', async id => {
    const v = literal({ project, name, id, now })
    const e = literal({ project, id, name, sessionId, now })
    const found = await run(`BEGIN IMMEDIATE;
INSERT INTO topics (project, id, name, archived_at, created_at, updated_at)
SELECT json_extract(${v}, '$.project'), json_extract(${v}, '$.id'), json_extract(${v}, '$.name'), NULL,
  json_extract(${v}, '$.now'), json_extract(${v}, '$.now')
WHERE NOT EXISTS (SELECT 1 FROM topics
  WHERE project = json_extract(${v}, '$.project') AND name = json_extract(${v}, '$.name') COLLATE NOCASE);
INSERT INTO events (project, item_id, title, session_id, at, actor, action, detail)
SELECT json_extract(${e}, '$.project'), json_extract(${e}, '$.id'), json_extract(${e}, '$.name'),
  json_extract(${e}, '$.sessionId'), json_extract(${e}, '$.now'), 'person', 'created', NULL
WHERE changes() = 1;
COMMIT;
SELECT id FROM topics
WHERE project = json_extract(${v}, '$.project') AND name = json_extract(${v}, '$.name') COLLATE NOCASE;`)
    const topic = found[0]?.id
    if (topic === undefined) throw new LedgerDbError('the topic was not written')

    return { id: String(topic), isNew: String(topic) === id }
  })
}

/**
 * Files a ledger session under a topic, or under Unsorted when `topic` is
 * null; its items go with it, since they name the session and not the
 * topic. The topic's `updated_at` moves, so the topic question offers it
 * first. The change is the person's, and waits as a {@link Note} naming
 * the topic.
 */
export async function attachSession(
  run: Runner,
  key: SessionKey,
  topic: string | null,
  sessionId: string,
  now: string,
): Promise<void> {
  const v = literal({ ...key, topic, sessionId, now })
  await run(`BEGIN IMMEDIATE;
UPDATE sessions SET topic = json_extract(${v}, '$.topic'), updated_at = json_extract(${v}, '$.now')
WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.session');
UPDATE topics SET updated_at = json_extract(${v}, '$.now')
WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.topic');
INSERT INTO events (project, item_id, title, session_id, at, actor, action, detail)
SELECT s.project, s.id, s.name, json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'), 'person',
  'attached', t.name
FROM sessions AS s LEFT JOIN topics AS t ON t.project = s.project AND t.id = s.topic
WHERE s.project = json_extract(${v}, '$.project') AND s.id = json_extract(${v}, '$.session');
COMMIT;`)
}

/**
 * Renames a topic; returns false when another topic of the project already
 * has the name, compared without regard to case.
 */
export async function renameTopic(run: Runner, key: TopicKey, name: string, sessionId: string, now: string): Promise<boolean> {
  const v = literal({ ...key, name, now })
  try {
    const found = await run(`BEGIN IMMEDIATE;
UPDATE topics SET name = json_extract(${v}, '$.name'), updated_at = json_extract(${v}, '$.now')
WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.topic')
RETURNING id;
${eventSql({ project: key.project, tracker: '', id: key.topic }, name, sessionId, now, 'person', 'renamed', null)}
COMMIT;`)
    return found.length > 0
  } catch (error) {
    if (isUniqueFailure(error)) return false
    throw error
  }
}

/** Renames a ledger session with the person's own words, which no prompt replaces. */
export async function renameSession(run: Runner, key: SessionKey, name: string, sessionId: string, now: string): Promise<void> {
  const v = literal({ ...key, name, now })
  await run(`BEGIN IMMEDIATE;
UPDATE sessions SET name = json_extract(${v}, '$.name'), name_source = 'person', updated_at = json_extract(${v}, '$.now')
WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.session');
${eventSql({ project: key.project, tracker: '', id: key.session }, name, sessionId, now, 'person', 'renamed', null)}
COMMIT;`)
}

/**
 * Merges one topic into another: every ledger session and question of
 * `source` moves to `target`, and `source` is deleted. The note names both.
 */
export async function mergeTopic(run: Runner, source: TopicKey, target: string, sessionId: string, now: string): Promise<void> {
  const v = literal({ ...source, target, sessionId, now })
  await run(`BEGIN IMMEDIATE;
INSERT INTO events (project, item_id, title, session_id, at, actor, action, detail)
SELECT s.project, s.id, s.name, json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'), 'person', 'merged',
  t.name
FROM topics AS s JOIN topics AS t ON t.project = s.project AND t.id = json_extract(${v}, '$.target')
WHERE s.project = json_extract(${v}, '$.project') AND s.id = json_extract(${v}, '$.topic');
UPDATE sessions SET topic = json_extract(${v}, '$.target'), updated_at = json_extract(${v}, '$.now')
WHERE project = json_extract(${v}, '$.project') AND topic = json_extract(${v}, '$.topic');
UPDATE questions SET topic = json_extract(${v}, '$.target')
WHERE project = json_extract(${v}, '$.project') AND topic = json_extract(${v}, '$.topic');
UPDATE topics SET updated_at = json_extract(${v}, '$.now')
WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.target');
DELETE FROM topics WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.topic');
COMMIT;`)
}

/**
 * Archives a topic, or makes an archived one active again. Its sessions
 * and items are unchanged; an archived topic is only folded out of view
 * and offered for nothing.
 */
export async function archiveTopic(
  run: Runner,
  key: TopicKey,
  isArchiving: boolean,
  sessionId: string,
  now: string,
): Promise<void> {
  const v = literal({ ...key, at: isArchiving ? now : null, now, sessionId, action: isArchiving ? 'archived' : 'unarchived' })
  await run(`BEGIN IMMEDIATE;
UPDATE topics SET archived_at = json_extract(${v}, '$.at'), updated_at = json_extract(${v}, '$.now')
WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.topic');
INSERT INTO events (project, item_id, title, session_id, at, actor, action, detail)
SELECT project, id, name, json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'), 'person',
  json_extract(${v}, '$.action'), NULL
FROM topics WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.topic');
COMMIT;`)
}

/**
 * Makes `from`'s writers write to `to` instead: its items move there,
 * every link to it is relinked, and `from`, now empty, is deleted. This is
 * how a Claude Code session continues an earlier ledger session; the note
 * names the session continued.
 */
export async function continueSession(
  run: Runner,
  project: string,
  from: string,
  to: string,
  sessionId: string,
  now: string,
): Promise<void> {
  const v = literal({ project, from, to, sessionId, now })
  await run(`BEGIN IMMEDIATE;
UPDATE items SET ledger_session = json_extract(${v}, '$.to')
WHERE project = json_extract(${v}, '$.project') AND ledger_session = json_extract(${v}, '$.from');
UPDATE session_links SET ledger_session = json_extract(${v}, '$.to'), linked_at = json_extract(${v}, '$.now')
WHERE project = json_extract(${v}, '$.project') AND ledger_session = json_extract(${v}, '$.from');
DELETE FROM sessions WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.from');
UPDATE sessions SET updated_at = json_extract(${v}, '$.now')
WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.to');
INSERT INTO events (project, item_id, title, session_id, at, actor, action, detail)
SELECT project, id, name, json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'), 'person', 'continued', NULL
FROM sessions WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.to');
COMMIT;`)
}

/**
 * The events a clear leaves for another agent to read: word of an earlier clear
 * and of an untracking, neither of which has an item left to be told of by.
 */
const UNREAD_WORD = `(action IN ('cleared', 'untracked') AND delivered = 0 AND session_id LIKE '${OTHER_AGENT}%')`

/**
 * Two statements around the deletes of a clear that leave each other agent
 * whose items go one `cleared` event, since their own events go with them:
 * `gather`, before the deletes, puts by what each is to be told of the rows of
 * `items` that `doomed` matches, and `tell`, after them, writes it. `cleared`
 * is the project, and the ID and title of what was cleared, as SQL.
 *
 * An agent is told the person's answer to a decision still open, or that they
 * settled one and how, if it stands so and the agent had not been told. The table is the connection's own and
 * goes when the script ends.
 */
const leavingWord = (doomed: string, tier: ClearTarget['tier'] | 'item', cleared: { project: string; id: string; title: string }, now: string) => ({
  gather: `CREATE TEMP TABLE told AS
SELECT raiser, json_group_array(json(item)) AS items FROM (
  SELECT items.session_id AS raiser, json_object('tracker', items.tracker, 'id', items.id, 'title', items.title, 'untold', json((
    SELECT json_object('action', e.action, 'detail', e.detail) FROM events AS e
    WHERE e.seq = CASE WHEN items.settled_at IS NULL THEN (${STANDING_ANSWER}) ELSE (
        SELECT MAX(s.seq) FROM events AS s
        WHERE s.project = items.project AND s.tracker = items.tracker AND s.item_id = items.id
          AND s.action IN ('resolved', 'dropped')) END
      AND (items.settled_at IS NULL OR (e.actor = 'person' AND e.delivered = 0 AND e.session_id = items.session_id))
  ))) AS item
  FROM items WHERE items.session_id LIKE '${OTHER_AGENT}%' AND ${doomed}
  ORDER BY items.created_at, items.id)
GROUP BY raiser;`,
  tell: `INSERT INTO events (project, item_id, title, session_id, at, actor, action, detail)
SELECT ${cleared.project}, ${cleared.id}, ${cleared.title}, raiser, ${now}, 'person', 'cleared',
  json_object('tier', '${tier}', 'items', json(items)) FROM told;`,
})

/**
 * Deletes a tier and everything beneath it: for a ledger session its
 * items, their events and its links; for a topic each of its sessions so,
 * then its questions and the topic; for a project every row it has. No tracker is touched.
 *
 * Changes waiting to be told to Claude about what goes are dropped with
 * it, and one note naming the clear (`title`) takes their place. Another agent
 * whose items go is left word of its own ({@link leavingWord}).
 */
export async function clearTier(run: Runner, target: ClearTarget, title: string, sessionId: string, now: string): Promise<void> {
  const id = target.tier === 'project' ? target.project : target.tier === 'topic' ? target.topic : target.session
  const v = literal({
    ...target,
    topic: 'topic' in target ? target.topic : null,
    session: 'session' in target ? target.session : null,
    id,
    title,
    now,
  })
  const project = `json_extract(${v}, '$.project')`
  // The ledger sessions the clear takes, as a subquery.
  const doomed =
    target.tier === 'session'
      ? `SELECT id FROM sessions WHERE project = ${project} AND id = json_extract(${v}, '$.session')`
      : target.tier === 'topic'
        ? `SELECT id FROM sessions WHERE project = ${project} AND topic = json_extract(${v}, '$.topic')`
        : `SELECT id FROM sessions WHERE project = ${project}`
  const tierEvents =
    target.tier === 'project'
      ? `DELETE FROM events WHERE project = ${project} AND NOT ${UNREAD_WORD};`
      : `DELETE FROM events WHERE project = ${project} AND NOT ${UNREAD_WORD} AND (
  (tracker = '' AND (item_id IN (${doomed}) OR item_id = json_extract(${v}, '$.topic')))
  OR (tracker, item_id) IN (SELECT tracker, id FROM items WHERE project = ${project} AND ledger_session IN (${doomed})));`
  const tail =
    target.tier === 'topic'
      ? `DELETE FROM questions WHERE project = ${project} AND topic = json_extract(${v}, '$.topic');
DELETE FROM topics WHERE project = ${project} AND id = json_extract(${v}, '$.topic');`
      : target.tier === 'project'
        ? `DELETE FROM questions WHERE project = ${project};
DELETE FROM topics WHERE project = ${project};
DELETE FROM projects WHERE root = ${project};`
        : ''
  const word = leavingWord(
    `items.project = ${project} AND items.ledger_session IN (${doomed})`,
    target.tier,
    { project, id: `json_extract(${v}, '$.id')`, title: `json_extract(${v}, '$.title')` },
    `json_extract(${v}, '$.now')`,
  )
  await run(`BEGIN IMMEDIATE;
${word.gather}
${tierEvents}
DELETE FROM items WHERE project = ${project} AND ledger_session IN (${doomed});
DELETE FROM session_links WHERE project = ${project} AND ledger_session IN (${doomed});
DELETE FROM sessions WHERE project = ${project} AND id IN (${doomed});
${tail}
${FORGET_SETTLED}
${sending(OTHERS_COMPLETE, `json_extract(${v}, '$.now')`)}
${eventSql({ project: target.project, tracker: '', id }, title, sessionId, now, 'person', 'cleared', target.tier)}
${word.tell}
COMMIT;`)
}

/**
 * Clears one settled item from the ledger: its row and its events go, and
 * one `cleared` event (detail `item`) is left for the note telling Claude,
 * or word for the other agent that raised it ({@link leavingWord}).
 * An outstanding item is left alone, since dropping or untracking is how
 * one is let go; returns whether the item was cleared. A ticket in its
 * tracker is never touched.
 */
export async function clearItem(run: Runner, key: ItemKey, sessionId: string, now: string): Promise<boolean> {
  const v = literal({ ...key, sessionId, now })
  const settled = `${isItem(v)} AND settled_at IS NOT NULL`
  const word = leavingWord(
    settled,
    'item',
    {
      project: `json_extract(${v}, '$.project')`,
      id: `json_extract(${v}, '$.id')`,
      title: `(SELECT title FROM items WHERE ${isItem(v)})`,
    },
    `json_extract(${v}, '$.now')`,
  )
  const found = await run(`BEGIN IMMEDIATE;
${word.gather}
DELETE FROM events WHERE project = json_extract(${v}, '$.project') AND tracker = json_extract(${v}, '$.tracker')
  AND item_id = json_extract(${v}, '$.id') AND NOT ${UNREAD_WORD} AND EXISTS (SELECT 1 FROM items WHERE ${settled});
INSERT INTO events (project, tracker, item_id, title, session_id, at, actor, action, detail)
SELECT project, tracker, id, title, json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'), 'person', 'cleared', 'item'
FROM items WHERE ${settled} AND session_id NOT LIKE '${OTHER_AGENT}%';
${word.tell}
DELETE FROM items WHERE ${settled};
COMMIT;
SELECT changes() AS cleared;`)

  return Number(found[0]?.cleared ?? 0) === 1
}

/** What opening a decision takes: the rest of its row is filled in here. */
export type NewDecision = {
  project: string
  ledgerSession: string
  title: string
  options: string[]
  source: Source
  sessionId: string
  // A decision recorded already answered, as a question the dialog put is.
  status: DecisionStatus
  resolution: string | null
  // What the person wrote of an open one in the dialog that put it, which Claude has read there.
  said?: string | null
}

/**
 * Adds a decision under a fresh ID and returns that ID. What the person wrote of
 * it is recorded in the same transaction, as a reply, so that the question is
 * never there without their words.
 */
export async function openDecision(run: Runner, decision: NewDecision, actor: Actor, now: string): Promise<string> {
  return withFreshId('D', async id => {
    const v = literal({ ...decision, id, now, options: json(decision.options) })
    const settled = decision.status === 'open' ? 'NULL' : `json_extract(${v}, '$.now')`
    const key = { project: decision.project, tracker: '', id }
    const { said = null } = decision
    await run(`BEGIN IMMEDIATE;
INSERT INTO items (project, id, ledger_session, kind, title, status, options, resolution, source, session_id,
  created_at, updated_at, settled_at)
VALUES (json_extract(${v}, '$.project'), json_extract(${v}, '$.id'), json_extract(${v}, '$.ledgerSession'), 'decision',
  json_extract(${v}, '$.title'), json_extract(${v}, '$.status'), json_extract(${v}, '$.options'),
  json_extract(${v}, '$.resolution'), json_extract(${v}, '$.source'), json_extract(${v}, '$.sessionId'),
  json_extract(${v}, '$.now'), json_extract(${v}, '$.now'), ${settled});
${eventSql(key, decision.title, decision.sessionId, now, actor, 'opened', null)}
${said === null ? '' : `${answerSql(key, { kind: 'reply', text: said }, decision.sessionId, now)};\n`}COMMIT;`)
    return id
  })
}

/** An answer the person sent from the pane: an option pressed, or a reply they wrote. */
export type SentAnswer = { kind: 'option'; option: string } | { kind: 'reply'; text: string }

/** Holds a row of `items` to the wording last edited at the `editedAt` of the literal `v`, or never when that is null. */
const isAsRead = (v: string): string => `
  AND NOT EXISTS (SELECT 1 FROM events AS e
    WHERE e.project = items.project AND e.tracker = items.tracker AND e.item_id = items.id
      AND e.action = 'edited' AND e.at > COALESCE(json_extract(${v}, '$.editedAt'), ''))`

/**
 * The SQL that records the person's answer to a decision that is open, without
 * its closing semicolon; `seen` as in {@link logAnswer}.
 */
const answerSql = (key: ItemKey, answer: SentAnswer, sessionId: string, now: string, seen?: { editedAt: string | null }): string => {
  const v = literal({
    ...key,
    editedAt: seen?.editedAt ?? null,
    action: answer.kind === 'option' ? 'answered' : 'replied',
    detail: answer.kind === 'option' ? answer.option : answer.text,
    sessionId,
    now,
  })

  return `INSERT INTO events (project, tracker, item_id, title, session_id, at, actor, action, detail, delivered)
SELECT project, tracker, id, title, json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'),
  'person', json_extract(${v}, '$.action'), json_extract(${v}, '$.detail'), 1
FROM items
WHERE ${isItem(v)} AND kind = 'decision' AND status = 'open'${seen === undefined ? '' : isAsRead(v)}`
}

/**
 * Records the answer the person gave in the pane to an open decision, as an
 * `answered` event holding the option or a `replied` one holding the reply's
 * text. The decision itself is left open, since whoever raised it judges
 * whether the answer settles it. The event is written delivered, as it is no
 * {@link Note}: Claude was sent the answer as a prompt of its own, or read it as
 * what came of a dialog, and another agent is given it from the decision until
 * that is settled.
 *
 * `seen`, for an answer no prompt carries with its question, is when the
 * decision had last been edited as the person read it: one reworded since is
 * not the question they answered.
 *
 * @returns Whether it was recorded: false, writing nothing, when the project
 *   has no such open decision, or it was reworded since.
 */
export async function logAnswer(
  run: Runner,
  key: ItemKey,
  answer: SentAnswer,
  sessionId: string,
  now: string,
  seen?: { editedAt: string | null },
): Promise<boolean> {
  const found = await run(`${answerSql(key, answer, sessionId, now, seen)}\nRETURNING item_id;`)

  return found.length > 0
}

/** What became of an answer: held with the batch, saved to be told, or refused, since the decision is not open or was reworded. */
export type GivenAnswer = 'held' | 'saved' | 'refused'

/**
 * Takes the person's answer to an open decision: held while they answer in a
 * batch (§5.7), and else saved, waiting for the Claude Code session `receiver`
 * or, for another agent, there for it to ask. Which, is decided as it is
 * written. The answer that completes another agent's set sends the set. One
 * held withdraws an answer that Claude has not been sent yet.
 *
 * `seen` is when the decision had last been edited as the person read it.
 * An answer given in the pane goes with the pane's chat when that is cleared.
 */
export async function giveAnswer(
  run: Runner,
  key: ItemKey,
  answer: SentAnswer,
  given: { receiver: string; isFromPane: boolean; now: string },
  seen: { editedAt: string | null },
): Promise<GivenAnswer> {
  const v = literal({
    ...key,
    editedAt: seen.editedAt,
    action: answer.kind === 'option' ? 'answered' : 'replied',
    detail: answer.kind === 'option' ? answer.option : answer.text,
    ...given,
  })
  const now = `json_extract(${v}, '$.now')`
  // No earlier than what it answers, though a clock may have been set back
  // since, or it would not stand.
  const at = `MAX(${now}, COALESCE((SELECT MAX(at) FROM events WHERE project = items.project AND item_id = items.id), ''))`
  // Written as one of a batch even when none is on, and then sent.
  const [found] = await run(`BEGIN IMMEDIATE;
INSERT OR REPLACE INTO held_answers (project, tracker, item_id, receiver, action, detail, is_from_pane, title, options, after_seq, at)
SELECT project, tracker, id, json_extract(${v}, '$.receiver'), json_extract(${v}, '$.action'), json_extract(${v}, '$.detail'),
  json_extract(${v}, '$.isFromPane'), title, options, (SELECT COALESCE(MAX(seq), 0) FROM events), ${at}
FROM items
WHERE ${isItem(v)} AND kind = 'decision' AND status = 'open'${isAsRead(v)};
CREATE TEMP TABLE given AS SELECT changes() AS answers;
DELETE FROM events WHERE (SELECT answers FROM given) = 1 AND ${IS_ON} AND actor = 'person' AND delivered = 0
  AND action IN ('answered', 'replied') AND project = json_extract(${v}, '$.project')
  AND tracker = json_extract(${v}, '$.tracker') AND item_id = json_extract(${v}, '$.id');
${sending(`(SELECT answers FROM given) = 1 AND CASE WHEN ${IS_ON} THEN ${OTHERS_COMPLETE} ELSE ${isItem(v)} END`, now)}
SELECT CASE WHEN (SELECT answers FROM given) = 0 THEN 'refused'
  WHEN EXISTS (SELECT 1 FROM held_answers JOIN items ON ${HELD_FOR} WHERE ${isItem(v)}) THEN 'held' ELSE 'saved' END AS outcome;
COMMIT;`)

  return String(found?.outcome) as GivenAnswer
}

/** Has the person's answers held from now on. */
export async function beginBatch(run: Runner): Promise<void> {
  await run('UPDATE batch SET is_on = 1;')
}

/** Sends every answer held that stands, in all projects, and holds no more; returns how many went. */
export async function leaveBatch(run: Runner, now: string): Promise<number> {
  const [found] = await run(`BEGIN IMMEDIATE;
UPDATE batch SET is_on = 0;
${sending('1', `json_extract(${literal({ now })}, '$.now')`)}
SELECT COUNT(*) AS sent FROM going;
COMMIT;`)

  return Number(found?.sent ?? 0)
}

/** Takes back the answers held to `keys`; returns how many there were. */
export async function takeBack(run: Runner, keys: readonly ItemKey[]): Promise<number> {
  const taken = await run(`DELETE FROM held_answers WHERE (project, tracker, item_id) IN (
  SELECT json_extract(value, '$.project'), json_extract(value, '$.tracker'), json_extract(value, '$.id') FROM json_each(${literal(keys)}))
RETURNING item_id;`)

  return taken.length
}

/** The sessions that are to receive an answer of a set with none left unanswered. It only reads, as {@link awaitedChats} does. */
export async function completeFor(run: Runner): Promise<string[]> {
  return (
    await run(`SELECT DISTINCT held_answers.receiver FROM held_answers JOIN items ON ${HELD_FOR}
WHERE ${HOLDS} AND ${SET} NOT IN (${INCOMPLETE}) ORDER BY held_answers.receiver;`)
  ).map(row => String(row.receiver))
}

/**
 * Sends each set that has no decision left unanswered and an answer for one of
 * the sessions `chats`, whole, whoever else is to receive some of it. For
 * the plugin in such a session, once that is in no turn. Returns how many answers went.
 */
export async function sendComplete(run: Runner, chats: readonly string[], now: string): Promise<number> {
  const theirs = `SELECT ${SET} FROM held_answers JOIN items ON ${HELD_FOR}
    WHERE ${HOLDS} AND held_answers.receiver IN (SELECT value FROM json_each(${literal(chats)}))`
  const [found] = await run(`BEGIN IMMEDIATE;
${sending(`${SET} IN (${theirs}) AND ${SET} NOT IN (${INCOMPLETE})`, `json_extract(${literal({ now })}, '$.now')`)}
SELECT COUNT(*) AS sent FROM going;
COMMIT;`)

  return Number(found?.sent ?? 0)
}

/**
 * Gives the answers from a pane whose chat went on as another, as after
 * `/clear`, to that one, held or waiting, and the open questions written to it.
 * Answers from elsewhere stay as they are.
 */
export async function readdress(run: Runner, from: string, to: string): Promise<void> {
  const v = literal({ from, to })
  await run(`BEGIN IMMEDIATE;
UPDATE held_answers SET receiver = json_extract(${v}, '$.to') WHERE receiver = json_extract(${v}, '$.from') AND is_from_pane = 1;
UPDATE events AS w SET session_id = json_extract(${v}, '$.to')
WHERE ${WAITS} AND w.session_id = json_extract(${v}, '$.from') AND w.is_from_pane = 1;
UPDATE questions SET chat = json_extract(${v}, '$.to') WHERE chat = json_extract(${v}, '$.from') AND closed_at IS NULL;
COMMIT;`)
}

/** How a decision is settled: `resolution` is its outcome, or why it was dropped, null when no words were given. */
export type Settlement = {
  status: Exclude<DecisionStatus, 'open'>
  resolution: string | null
}

/** How settling a decision ended: done, no such decision, reworded since it was read, or the settlement it already had. */
export type SettleOutcome = { kind: 'settled' } | { kind: 'missing' } | { kind: 'reworded' } | ({ kind: 'already' } & Settlement)

/**
 * Settles an open decision and records who did it. One already settled is
 * left as it is, and its settlement returned: of several sessions or tools
 * settling the same decision, the first is kept, as the check and the write
 * are one transaction. A change by the person waits as a {@link Note} for
 * the session it was made in.
 *
 * `seen` is when the decision had last been edited as the person read it: one
 * reworded since is not the question they settled, and is left open.
 */
export async function settleDecision(
  ...args: [run: Runner, key: ItemKey, settlement: Settlement, actor: Actor, sessionId: string, now: string]
): Promise<Exclude<SettleOutcome, { kind: 'reworded' }>>
export async function settleDecision(
  ...args: [run: Runner, key: ItemKey, settlement: Settlement, actor: Actor, sessionId: string, now: string, seen: { editedAt: string | null }]
): Promise<SettleOutcome>
export async function settleDecision(
  run: Runner,
  key: ItemKey,
  settlement: Settlement,
  actor: Actor,
  sessionId: string,
  now: string,
  seen?: { editedAt: string | null },
): Promise<SettleOutcome> {
  const v = literal({ ...key, ...settlement, actor, sessionId, now, editedAt: seen?.editedAt ?? null })
  const isOpen = `${isItem(v)} AND kind = 'decision' AND status = 'open'${seen === undefined ? '' : isAsRead(v)}`
  const [found] = await run(`BEGIN IMMEDIATE;
INSERT INTO events (project, tracker, item_id, title, session_id, at, actor, action, detail)
SELECT project, tracker, id, title, json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'),
  json_extract(${v}, '$.actor'), json_extract(${v}, '$.status'), json_extract(${v}, '$.resolution')
FROM items
WHERE ${isOpen};
UPDATE items SET
  status = json_extract(${v}, '$.status'),
  resolution = json_extract(${v}, '$.resolution'),
  updated_at = json_extract(${v}, '$.now'),
  settled_at = json_extract(${v}, '$.now')
WHERE ${isOpen};
CREATE TEMP TABLE given AS SELECT changes() AS settled;
${FORGET_SETTLED}
${sending(OTHERS_COMPLETE, `json_extract(${v}, '$.now')`)}
SELECT (SELECT settled FROM given) AS settled, status, resolution FROM items
WHERE ${isItem(v)} AND kind = 'decision';
COMMIT;`)
  if (found === undefined) return { kind: 'missing' }
  if (Number(found.settled) > 0) return { kind: 'settled' }
  if (found.status === 'open') return { kind: 'reworded' }

  return { kind: 'already', status: found.status as Settlement['status'], resolution: textOrNull(found.resolution) }
}

/**
 * Makes a settled decision open again, without the resolution it had, on the
 * person's behalf, who alone may; it waits as a {@link Note}. Returns false,
 * changing nothing, when the project has no such decision or it is open.
 */
export async function reopenDecision(run: Runner, key: ItemKey, sessionId: string, now: string): Promise<boolean> {
  const v = literal({ ...key, sessionId, now })
  const found = await run(`BEGIN IMMEDIATE;
UPDATE items SET status = 'open', resolution = NULL, updated_at = json_extract(${v}, '$.now'), settled_at = NULL
WHERE ${isItem(v)} AND kind = 'decision' AND status <> 'open';
INSERT INTO events (project, tracker, item_id, title, session_id, at, actor, action, detail)
SELECT project, tracker, id, title, json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'), 'person', 'reopened', NULL
FROM items
WHERE changes() = 1 AND ${isItem(v)}
RETURNING item_id;
COMMIT;`)

  return found.length > 0
}

/**
 * Records the bead the person promoted a decision to, which waits as a
 * {@link Note}. The decision's standing is left alone, as another session may
 * have settled it since the person's pane last read it. Returns false when
 * the project has no such decision.
 */
export async function promoteDecision(run: Runner, key: ItemKey, bead: string, sessionId: string, now: string): Promise<boolean> {
  const v = literal({ ...key, bead, sessionId, now })
  const found = await run(`BEGIN IMMEDIATE;
UPDATE items SET promoted_to = json_extract(${v}, '$.bead'), updated_at = json_extract(${v}, '$.now')
WHERE ${isItem(v)} AND kind = 'decision';
INSERT INTO events (project, tracker, item_id, title, session_id, at, actor, action, detail)
SELECT project, tracker, id, title, json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'), 'person', 'promoted',
  json_extract(${v}, '$.bead')
FROM items
WHERE changes() = 1 AND ${isItem(v)}
RETURNING item_id;
COMMIT;`)

  return found.length > 0
}

/** A change to an open decision's wording: null leaves that part as it is. */
export type DecisionEdit = {
  title: string | null
  // When given, replaces the list whole.
  options: string[] | null
}

/** How an edit ended: made, or why not. */
export type EditOutcome = 'edited' | 'missing' | 'settled' | 'unchanged'

/**
 * Changes an open decision's title, options, or both, keeping its ID, and
 * records it as Claude's `edited` event whose detail is the wording it
 * replaced, `{"title": …, "options": […]}`. A settled decision is left
 * alone, as is one the edit would not change. The event is written first,
 * since it copies the old wording from the row; it carries the new title,
 * as every event carries the title the item has after it.
 */
export async function editDecision(
  run: Runner,
  key: ItemKey,
  edit: DecisionEdit,
  sessionId: string,
  now: string,
): Promise<EditOutcome> {
  const v = literal({
    ...key,
    title: edit.title,
    options: edit.options === null ? null : json(edit.options),
    sessionId,
    now,
  })
  const newTitle = `COALESCE(json_extract(${v}, '$.title'), title)`
  const newOptions = `COALESCE(json_extract(${v}, '$.options'), options)`
  const editable = `${isItem(v)}
  AND kind = 'decision' AND status = 'open' AND (${newTitle} <> title OR ${newOptions} <> options)`
  const found = await run(`BEGIN IMMEDIATE;
INSERT INTO events (project, tracker, item_id, title, session_id, at, actor, action, detail)
SELECT project, tracker, id, ${newTitle}, json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'), 'agent', 'edited',
  json_object('title', title, 'options', json(options))
FROM items
WHERE ${editable};
UPDATE items SET title = ${newTitle}, options = ${newOptions}, updated_at = json_extract(${v}, '$.now')
WHERE ${editable};
SELECT CASE WHEN changes() > 0 THEN 'edited' ELSE COALESCE((
  SELECT CASE WHEN status = 'open' THEN 'unchanged' ELSE 'settled' END FROM items
  WHERE ${isItem(v)} AND kind = 'decision'
), 'missing') END AS outcome;
COMMIT;`)

  return String(found[0]?.outcome ?? 'missing') as EditOutcome
}

/** What tracking a ticket takes: the rest of its row is filled in here. */
export type NewTicket = {
  tracker: string
  id: string
  title: string
  // The tracker's own word; empty when none was reported.
  status: string
  // Whether that status counts as outstanding.
  isOpen: boolean
  // Whether the tracker itself was just asked, rather than the caller
  // saying what it knows of the ticket.
  isChecked: boolean
  url: string | null
  source: Source
}

/**
 * Starts tracking a ticket in the ledger session `key`; one already tracked
 * anywhere in the project is left as and where it is, and nothing is
 * logged. Returns whether this call tracked it: false tells the caller that
 * what it gave was not written. Its status counts as reported now, and as
 * checked now too when `isChecked`.
 */
export async function trackTicket(
  run: Runner,
  key: SessionKey,
  ticket: NewTicket,
  actor: Actor,
  sessionId: string,
  now: string,
): Promise<boolean> {
  const v = literal({ ...key, ...ticket, actor, sessionId, now })
  const at = `json_extract(${v}, '$.now')`
  const found = await run(`BEGIN IMMEDIATE;
INSERT INTO items (project, tracker, id, ledger_session, kind, title, status, url, source, session_id, created_at,
  updated_at, settled_at, reported_at, checked_at)
VALUES (json_extract(${v}, '$.project'), json_extract(${v}, '$.tracker'), json_extract(${v}, '$.id'),
  json_extract(${v}, '$.session'), 'ticket', json_extract(${v}, '$.title'), json_extract(${v}, '$.status'),
  json_extract(${v}, '$.url'), json_extract(${v}, '$.source'), json_extract(${v}, '$.sessionId'), ${at},
  ${at}, ${ticket.isOpen ? 'NULL' : at}, ${at}, ${ticket.isChecked ? at : 'NULL'})
ON CONFLICT (project, tracker, id) DO NOTHING;
INSERT INTO events (project, tracker, item_id, title, session_id, at, actor, action, detail)
SELECT json_extract(${v}, '$.project'), json_extract(${v}, '$.tracker'), json_extract(${v}, '$.id'),
  json_extract(${v}, '$.title'), json_extract(${v}, '$.sessionId'), ${at}, json_extract(${v}, '$.actor'), 'tracked', NULL
WHERE changes() = 1;
COMMIT;
SELECT changes() AS tracked;`)

  return Number(found[0]?.tracked ?? 0) === 1
}

/** What to change of a ticket already tracked; a field left out stays as it is. */
export type TicketChange = {
  title?: string
  url?: string
  // The tracker's own word.
  status?: string
  // Whether it is outstanding: false settles it, true makes it outstanding again.
  isOpen?: boolean
}

/**
 * Changes a tracked ticket by what someone says of it, and records who did;
 * returns false when the project has no such ticket. It stays in its ledger
 * session. A status counts as reported now; so does a standing, but only
 * where no status is on record, since a new day beside an old word would
 * say the word was heard then. The tracker does not count as asked. A change
 * by the person waits as a {@link Note}, unless it leaves the ticket's
 * standing as it was, which is nothing to tell and is not logged.
 *
 * The event names what the change did: `resolved` or `reopened` when the
 * ticket's standing changes, else `refreshed` for a report and `edited` for
 * the rest. It is written first, since only the row as it was tells, and
 * carries the title the ticket has after it, as every event does.
 */
export async function updateTicket(
  run: Runner,
  key: ItemKey,
  change: TicketChange,
  actor: Actor,
  sessionId: string,
  now: string,
): Promise<boolean> {
  const v = literal({
    project: key.project,
    tracker: key.tracker,
    id: key.id,
    title: change.title ?? null,
    url: change.url ?? null,
    status: change.status ?? null,
    isOpen: change.isOpen ?? null,
    actor,
    sessionId,
    now,
  })
  const isReport = change.status !== undefined || change.isOpen !== undefined
  const newTitle = `COALESCE(json_extract(${v}, '$.title'), title)`
  const settles = `(json_extract(${v}, '$.isOpen') = 0 AND settled_at IS NULL)`
  const reopens = `(json_extract(${v}, '$.isOpen') = 1 AND settled_at IS NOT NULL)`
  const reportedAt =
    change.status !== undefined
      ? `json_extract(${v}, '$.now')`
      : change.isOpen !== undefined
        ? `CASE status WHEN '' THEN json_extract(${v}, '$.now') ELSE reported_at END`
        : 'reported_at'
  const found = await run(`BEGIN IMMEDIATE;
INSERT INTO events (project, tracker, item_id, title, session_id, at, actor, action, detail)
SELECT project, tracker, id, ${newTitle}, json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'),
  json_extract(${v}, '$.actor'),
  CASE
    WHEN ${settles} THEN 'resolved'
    WHEN ${reopens} THEN 'reopened'
    ELSE ${isReport ? "'refreshed'" : "'edited'"}
  END,
  json_extract(${v}, '$.status')
FROM items
WHERE ${isItem(v)} AND kind = 'ticket'${actor === 'person' ? ` AND (${settles} OR ${reopens})` : ''};
UPDATE items SET
  title = ${newTitle},
  url = COALESCE(json_extract(${v}, '$.url'), url),
  status = COALESCE(json_extract(${v}, '$.status'), status),
  updated_at = json_extract(${v}, '$.now'),
  reported_at = ${reportedAt},
  settled_at = CASE json_extract(${v}, '$.isOpen')
    WHEN 1 THEN NULL
    WHEN 0 THEN COALESCE(settled_at, json_extract(${v}, '$.now'))
    ELSE settled_at END
WHERE ${isItem(v)} AND kind = 'ticket'
RETURNING id;
COMMIT;`)

  return found.length > 0
}

/**
 * Writes what `tracker`, just asked, now says of its tickets: each one's
 * status and, when given, its title. Tickets not tracked, and another
 * tracker's of the same ID, are left alone.
 */
export async function refreshTickets(
  run: Runner,
  project: string,
  tracker: string,
  states: TicketState[],
  now: string,
): Promise<void> {
  if (states.length === 0) return
  const v = literal({ project, tracker, now, states })
  await run(`UPDATE items SET
  title = COALESCE(json_extract(s.value, '$.title'), items.title),
  status = json_extract(s.value, '$.status'),
  updated_at = json_extract(${v}, '$.now'),
  reported_at = json_extract(${v}, '$.now'),
  checked_at = json_extract(${v}, '$.now'),
  settled_at = CASE WHEN json_extract(s.value, '$.isOpen') THEN NULL
    ELSE COALESCE(items.settled_at, json_extract(${v}, '$.now')) END
FROM json_each(json_extract(${v}, '$.states')) AS s
WHERE items.project = json_extract(${v}, '$.project') AND items.tracker = json_extract(${v}, '$.tracker')
  AND items.kind = 'ticket' AND items.id = json_extract(s.value, '$.id');`)
}

/**
 * Notes that a tracker was asked about tickets and gave no answer to go by.
 * Their status, its day and their standing are left alone, so the check
 * reads as later than the report and the status as an old one.
 */
export async function markChecked(run: Runner, keys: ItemKey[], now: string): Promise<void> {
  if (keys.length === 0) return
  const v = literal({ keys: keys.map(({ project, tracker, id }) => ({ project, tracker, id })), now })
  await run(`UPDATE items SET checked_at = json_extract(${v}, '$.now')
FROM json_each(json_extract(${v}, '$.keys')) AS k
WHERE items.project = json_extract(k.value, '$.project') AND items.tracker = json_extract(k.value, '$.tracker')
  AND items.id = json_extract(k.value, '$.id') AND items.kind = 'ticket';`)
}

/** The IDs of a project's tickets in `tracker` that it may still change: every one not `gone`. */
export async function trackedTickets(run: Runner, project: string, tracker: string): Promise<string[]> {
  const v = literal({ project, tracker })
  const found = await run(`SELECT id FROM items
WHERE project = json_extract(${v}, '$.project') AND tracker = json_extract(${v}, '$.tracker')
  AND kind = 'ticket' AND status <> 'gone';`)

  return found.map(row => String(row.id))
}

/**
 * The SQL moving an item into another ledger session of its project and
 * logging the move, in the caller's transaction; `v` holds the item's
 * key, the `target` session, `sessionId` and `now`. Only the
 * item's ledger session and update time change: who recorded it, and
 * when, stay. Nothing is written when the item is already there or the
 * target is not a session of the item's project. The note names the
 * target session and its topic.
 */
const moveSql = (v: string): string => `UPDATE items SET ledger_session = json_extract(${v}, '$.target'), updated_at = json_extract(${v}, '$.now')
WHERE ${isItem(v)}
  AND ledger_session <> json_extract(${v}, '$.target')
  AND EXISTS (SELECT 1 FROM sessions WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.target'));
INSERT INTO events (project, tracker, item_id, title, session_id, at, actor, action, detail)
SELECT i.project, i.tracker, i.id, i.title, json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'), 'person', 'moved',
  s.id || ' (' || s.name || ')' || CASE WHEN t.name IS NULL THEN ' in Unsorted' ELSE ' in topic "' || t.name || '"' END
FROM items AS i
JOIN sessions AS s ON s.project = i.project AND s.id = i.ledger_session
LEFT JOIN topics AS t ON t.project = s.project AND t.id = s.topic
WHERE changes() = 1 AND ${isItem(v, 'i')};`

/**
 * Moves an item into another ledger session of its project, and with it
 * into that session's topic; returns whether it moved. An item moves only
 * within its project, whose IDs it is unique among, and only the person
 * moves one; the move waits as a {@link Note}.
 */
export async function moveItem(run: Runner, item: ItemKey, target: SessionKey, sessionId: string, now: string): Promise<boolean> {
  if (target.project !== item.project) return false
  const v = literal({ ...item, target: target.session, sessionId, now })
  const found = await run(`BEGIN IMMEDIATE;
${moveSql(v)}
COMMIT;
SELECT changes() AS moved;`)

  return Number(found[0]?.moved ?? 0) === 1
}

/**
 * Moves an item into a new ledger session made for it under `topic` (null
 * for Unsorted), named `name` and already asked about a topic, since it
 * was made in one; returns the new session's ID, or null when the item is
 * gone and nothing was made.
 */
export async function moveItemToNewSession(
  run: Runner,
  item: ItemKey,
  topic: string | null,
  name: string,
  sessionId: string,
  now: string,
): Promise<string | null> {
  return withFreshId('S', async id => {
    const v = literal({ ...item, target: id, topic, name, sessionId, now })
    const found = await run(`BEGIN IMMEDIATE;
INSERT INTO sessions (project, id, topic, name, name_source, topic_asked_at, created_at, updated_at)
SELECT json_extract(${v}, '$.project'), json_extract(${v}, '$.target'), json_extract(${v}, '$.topic'),
  json_extract(${v}, '$.name'), 'prompt', json_extract(${v}, '$.now'), json_extract(${v}, '$.now'), json_extract(${v}, '$.now')
WHERE EXISTS (SELECT 1 FROM items WHERE ${isItem(v)});
${moveSql(v)}
COMMIT;
SELECT changes() AS moved;`)

    return Number(found[0]?.moved ?? 0) === 1 ? id : null
  })
}

/**
 * Stops tracking an item: its row goes, and the person's untracking waits as a
 * {@link Note}. Returns whether it was there: one already gone, as by another
 * program, is nothing to tell of.
 */
export async function untrack(run: Runner, key: ItemKey, title: string, sessionId: string, now: string): Promise<boolean> {
  const v = literal({ ...key, title, sessionId, now, action: 'untracked' })
  const found = await run(`BEGIN IMMEDIATE;
DELETE FROM items WHERE ${isItem(v)};
INSERT INTO events (project, tracker, item_id, title, session_id, at, actor, action)
SELECT json_extract(${v}, '$.project'), json_extract(${v}, '$.tracker'), json_extract(${v}, '$.id'), json_extract(${v}, '$.title'),
  json_extract(${v}, '$.sessionId'), json_extract(${v}, '$.now'), 'person', json_extract(${v}, '$.action')
WHERE changes() = 1
RETURNING item_id;
COMMIT;`)

  return found.length > 0
}

/**
 * The person's changes that a session (`v`, a literal holding `sessionId`) has
 * not been told of, as a condition on `events`. An answer that waits is none of
 * them: it is sent whole, by {@link takeAnswers}.
 */
const isUntold = (v: string): string =>
  `session_id = json_extract(${v}, '$.sessionId') AND actor = 'person' AND delivered = 0 AND action NOT IN ('answered', 'replied')`

/** An event's row as the change it tells of. */
const toNote = (row: Record<string, unknown>): Note => ({
  tracker: String(row.tracker),
  itemId: String(row.item_id),
  title: String(row.title),
  action: String(row.action) as Action,
  detail: textOrNull(row.detail),
})

/**
 * The person's changes in this session that Claude has not been told of,
 * oldest first, marked told in the same transaction so no prompt carries
 * one twice.
 */
export async function takeNotes(run: Runner, sessionId: string): Promise<Note[]> {
  const v = literal({ sessionId })
  const found = await run(`BEGIN IMMEDIATE;
SELECT item_id, tracker, title, action, detail FROM events
WHERE ${isUntold(v)}
ORDER BY seq;
UPDATE events SET delivered = 1
WHERE ${isUntold(v)};
COMMIT;`)

  return found.map(toNote)
}

/**
 * What tells one event from every other. Its `seq` alone does not: SQLite gives
 * the number of a deleted last row to the next one, and a clear deletes events.
 */
export type EventMark = { seq: number; itemId: string; action: string; at: string }

/**
 * The same changes, left unmarked, for a prompt that may yet not reach
 * Claude: once it has, {@link markTold} marks the events in `read`.
 */
export async function readNotes(run: Runner, sessionId: string): Promise<{ notes: Note[]; read: EventMark[] }> {
  const v = literal({ sessionId })
  const found = await run(`SELECT seq, at, item_id, tracker, title, action, detail FROM events WHERE ${isUntold(v)} ORDER BY seq;`)

  return {
    notes: found.map(toNote),
    read: found.map(row => ({ seq: Number(row.seq), itemId: String(row.item_id), action: String(row.action), at: String(row.at) })),
  }
}

/** Marks as told the changes {@link readNotes} gave in `read`, and none made since. */
export async function markTold(run: Runner, sessionId: string, read: readonly EventMark[]): Promise<void> {
  const v = literal({ sessionId, read })
  await run(`UPDATE events SET delivered = 1 WHERE ${isUntold(v)} AND (seq, item_id, action, at) IN (
  SELECT json_extract(value, '$.seq'), json_extract(value, '$.itemId'), json_extract(value, '$.action'), json_extract(value, '$.at')
  FROM json_each(${v}, '$.read'));`)
}

/** An answer taken to be sent to Claude, and what {@link returnAnswers} finds it by. */
export type TakenAnswer = { key: ItemKey; said: SentAnswer; mark: EventMark }

/** An answer that waits for a Claude chat, standing or not, as a condition on `events` as `w`. */
const WAITS = `w.actor = 'person' AND w.delivered = 0 AND w.action IN ('answered', 'replied')`

/** The Claude chats that an answer waits for, standing or not. It only reads: every session looks at each write. */
export async function awaitedChats(run: Runner): Promise<string[]> {
  return (await run(`SELECT DISTINCT w.session_id FROM events AS w WHERE ${WAITS} ORDER BY w.session_id;`)).map(row => String(row.session_id))
}

/** The Claude chats that a question was written to which still waits. */
export async function askedChats(run: Runner): Promise<string[]> {
  return (await run(`SELECT DISTINCT chat FROM questions WHERE chat IS NOT NULL AND ${QUESTION_WAITS} ORDER BY chat;`)).map(row => String(row.chat))
}

/**
 * Takes every answer that waits for one of the Claude chats `chats` and still
 * stands, oldest first, marking them delivered in the same transaction: of
 * several processes of one chat, one gets them all. Those that no longer
 * stand are marked too, and never given.
 */
export async function takeAnswers(run: Runner, chats: readonly string[]): Promise<TakenAnswer[]> {
  const waits = `${WAITS} AND w.session_id IN (SELECT value FROM json_each(${literal(chats)}))`
  const rows = await run(`BEGIN IMMEDIATE;
SELECT w.seq, w.project, w.tracker, w.item_id, w.at, w.action, w.detail FROM events AS w
WHERE ${waits} AND EXISTS (SELECT 1 FROM items
    WHERE items.project = w.project AND items.tracker = w.tracker AND items.id = w.item_id AND w.seq = (${STANDING_ANSWER}))
ORDER BY w.seq;
UPDATE events AS w SET delivered = 1 WHERE ${waits};
COMMIT;`)

  return rows.map(row => {
    const [itemId, action, detail] = [String(row.item_id), String(row.action), String(row.detail)]
    return {
      key: { project: String(row.project), tracker: String(row.tracker), id: itemId },
      said: action === 'answered' ? { kind: 'option', option: detail } : { kind: 'reply', text: detail },
      mark: { seq: Number(row.seq), itemId, action, at: String(row.at) },
    }
  })
}

/**
 * Leaves the answers that {@link takeAnswers} gave, and that did not reach
 * Claude, waiting as they were; but for one to a decision that the person has
 * since held another to, which is withdrawn as {@link giveAnswer} would have.
 * One held before it was given, which a version without the batch leaves there,
 * is the older of the two and does not count.
 */
export async function returnAnswers(run: Runner, marks: readonly EventMark[]): Promise<void> {
  const isMarked = `(seq, item_id, action, at) IN (
  SELECT json_extract(value, '$.seq'), json_extract(value, '$.itemId'), json_extract(value, '$.action'), json_extract(value, '$.at')
  FROM json_each(${literal(marks)}))`
  await run(`BEGIN IMMEDIATE;
DELETE FROM events WHERE ${isMarked} AND EXISTS (SELECT 1 FROM held_answers AS h
  WHERE h.project = events.project AND h.tracker = events.tracker AND h.item_id = events.item_id AND h.after_seq >= events.seq);
UPDATE events SET delivered = 0 WHERE ${isMarked};
COMMIT;`)
}

/**
 * Deletes what has aged past `cutoff` (ISO 8601): settled items, events but
 * for an open decision's answer that stands ({@link STANDING_ANSWER}),
 * ledger sessions left with no items, with their links, and projects left
 * with no sessions, topics or items. `keep`, the session's own ledger
 * session, is never pruned, so capture always has a place to write.
 * Outstanding items and topics are never pruned: only the person drops or
 * clears those. A project is pruned only once it is as old as the cutoff,
 * since a session links in two steps (the project, then its ledger
 * session) and a new project is empty between them.
 */
export async function prune(run: Runner, cutoff: string, keep: SessionKey | null): Promise<void> {
  const v = literal({ cutoff, project: keep?.project ?? null, session: keep?.session ?? null })
  const empty = `SELECT s.project, s.id FROM sessions AS s
  WHERE s.updated_at < json_extract(${v}, '$.cutoff')
    AND NOT EXISTS (SELECT 1 FROM items AS i WHERE i.project = s.project AND i.ledger_session = s.id)
    AND NOT (s.project IS json_extract(${v}, '$.project') AND s.id IS json_extract(${v}, '$.session'))`
  await run(`BEGIN IMMEDIATE;
DELETE FROM items WHERE settled_at IS NOT NULL AND settled_at < json_extract(${v}, '$.cutoff');
DELETE FROM events WHERE at < json_extract(${v}, '$.cutoff')
  AND seq NOT IN (SELECT answer FROM (
    SELECT (${STANDING_ANSWER}) AS answer FROM items WHERE kind = 'decision' AND status = 'open') WHERE answer IS NOT NULL);
DELETE FROM questions WHERE closed_at IS NOT NULL AND closed_at < json_extract(${v}, '$.cutoff');
DELETE FROM session_links WHERE (project, ledger_session) IN (${empty});
DELETE FROM sessions WHERE (project, id) IN (${empty});
DELETE FROM projects
  WHERE first_seen < json_extract(${v}, '$.cutoff')
    AND NOT EXISTS (SELECT 1 FROM sessions AS s WHERE s.project = projects.root)
    AND NOT EXISTS (SELECT 1 FROM topics AS t WHERE t.project = projects.root)
    AND NOT EXISTS (SELECT 1 FROM items AS i WHERE i.project = projects.root)
    AND NOT EXISTS (SELECT 1 FROM questions AS q WHERE q.project = projects.root);
COMMIT;`)
}

/** The SQL condition matching the one question a {@link QuestionKey} names, read from the literal `v`. */
const isQuestion = (v: string): string => `questions.project = json_extract(${v}, '$.project') AND questions.id = json_extract(${v}, '$.id')`

/**
 * The SQL adding what was said to a question, when the condition `when`
 * holds; `v` holds its key, `words`, `isAsking` and `now`.
 */
const addWords = (v: string, who: 'person' | 'agent', when: string): string => `INSERT INTO question_words (project, question, place, who, words, is_asking, at)
SELECT questions.project, questions.id, COALESCE(${LAST_WORDS}, 0) + 1, '${who}', json_extract(${v}, '$.words'), json_extract(${v}, '$.isAsking'),
  json_extract(${v}, '$.now')
FROM questions WHERE ${isQuestion(v)} AND ${when};`

/** Puts down a question of the person's, and returns its ID. Nobody is told of it here. */
export async function putQuestion(
  run: Runner,
  question: { project: string; topic: string | null; words: string; isUrgent: boolean },
  now: string,
): Promise<string> {
  return withFreshId('Q', async id => {
    const v = literal({ ...question, id, isAsking: false, now })
    await run(`BEGIN IMMEDIATE;
INSERT INTO projects (root, first_seen) VALUES (json_extract(${v}, '$.project'), json_extract(${v}, '$.now')) ON CONFLICT (root) DO NOTHING;
INSERT INTO questions (project, id, topic, is_urgent, created_at)
VALUES (json_extract(${v}, '$.project'), json_extract(${v}, '$.id'), json_extract(${v}, '$.topic'), json_extract(${v}, '$.isUrgent'),
  json_extract(${v}, '$.now'));
${addWords(v, 'person', '1')}
COMMIT;`)

    return id
  })
}

/** Changes one question, by what to `set` of it and on which condition; `given` is `$.given` in it. Returns whether it did. */
async function changeQuestion(run: Runner, key: QuestionKey, given: unknown, set: (v: string) => string): Promise<boolean> {
  const v = literal({ ...key, given })
  const found = await run(`UPDATE questions SET ${set(v)} AND ${isQuestion(v)} RETURNING id;`)

  return found.length > 0
}

/**
 * Has the person write more on a question, which then waits again, also where
 * it was closed. An answer that came as they wrote is still new. Returns
 * whether it is there.
 */
export async function writeOnQuestion(run: Runner, key: QuestionKey, words: string, now: string): Promise<boolean> {
  const v = literal({ ...key, words, isAsking: false, now })
  const found = await run(`BEGIN IMMEDIATE;
UPDATE questions SET closed_at = NULL WHERE ${isQuestion(v)};
${addWords(v, 'person', '1')}
SELECT id FROM questions WHERE ${isQuestion(v)};
COMMIT;`)

  return found.length > 0
}

/**
 * What became of the agent's answer: `taken`, or `more` when the person had
 * written meanwhile what it was not told, which still waits; `closed`, when
 * the person closed the question, and `missing` write nothing.
 */
export type QuestionReply = { kind: 'taken' } | { kind: 'more'; words: string[] } | { kind: 'closed' } | { kind: 'missing' }

/**
 * Has the agent of the chat `sessionId` answer a question, or ask back. It
 * answers what was told of it; where nobody was told, all that is there. What
 * is given back counts as told, since the chat gets it with this answer's
 * result. A message that the person is changing stays theirs, and goes after
 * the answer.
 */
export async function answerQuestion(
  run: Runner,
  key: QuestionKey,
  answer: { words: string; isAsking: boolean },
  sessionId: string,
  now: string,
): Promise<QuestionReply> {
  const v = literal({ ...key, ...answer, sessionId, now })
  const isOpen = 'questions.closed_at IS NULL'
  // The place of the message that is being changed; 0 where none is.
  const kept = '(SELECT place FROM kept)'
  const move = (from: string, to: string) => `UPDATE question_words SET place = ${to}
WHERE project = json_extract(${v}, '$.project') AND question = json_extract(${v}, '$.id') AND place = ${from} AND ${kept} > 0;`
  const [found] = await run(`BEGIN IMMEDIATE;
CREATE TEMP TABLE kept AS SELECT COALESCE((SELECT ${LAST_WORDS} FROM questions
  WHERE ${isQuestion(v)} AND ${isOpen} AND ${QUESTION_IS_HELD} AND told > 0 AND ${LAST_WORDS} > told), 0) AS place;
UPDATE questions SET answered = MAX(answered, CASE told WHEN 0 THEN ${LAST_WORDS} ELSE told END) WHERE ${isQuestion(v)} AND ${isOpen};
CREATE TEMP TABLE more AS SELECT w.place, w.words FROM question_words AS w JOIN questions ON w.project = questions.project AND w.question = questions.id
WHERE ${isQuestion(v)} AND ${isOpen} AND w.who = 'person' AND w.place > questions.answered AND w.place <> ${kept};
${addWords(v, 'agent', isOpen)}
${move(kept, '0')}
${move(`${kept} + 1`, kept)}
${move('0', `${kept} + 1`)}
UPDATE questions SET told = CASE ${kept} WHEN 0 THEN ${LAST_WORDS} ELSE ${kept} END,
  seen = CASE ${kept} WHEN 0 THEN seen ELSE MIN(seen, ${kept} - 1) END, told_to = json_extract(${v}, '$.sessionId') WHERE ${isQuestion(v)} AND ${isOpen};
SELECT ${isOpen} AS is_open, (SELECT json_group_array(words) FROM (SELECT words FROM more ORDER BY place)) AS more
FROM questions WHERE ${isQuestion(v)};
COMMIT;`)
  if (found === undefined) return { kind: 'missing' }
  if (Number(found.is_open) === 0) return { kind: 'closed' }
  const words = JSON.parse(String(found.more)) as string[]

  return words.length === 0 ? { kind: 'taken' } : { kind: 'more', words }
}

/**
 * Holds back the last message on a question for two minutes, as the person is
 * changing it: whoever does so holds it again before that is over, and it goes
 * out as it is where they are gone. `before` is the message as they read it.
 * Returns whether it can be changed: it is still that, and no agent was given
 * it.
 */
export async function holdQuestion(run: Runner, key: QuestionKey, before: string): Promise<boolean> {
  const v = literal({ ...key, before })
  const found = await run(`UPDATE questions SET held_until = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+2 minutes')
WHERE ${isQuestion(v)} AND ${isChangeable(v)} RETURNING id;`)

  return found.length > 0
}

/** Holds a question back no more. Returns whether it was. */
export const releaseQuestion = (run: Runner, key: QuestionKey): Promise<boolean> =>
  changeQuestion(run, key, null, () => 'held_until = NULL WHERE held_until IS NOT NULL')

/**
 * Changes the last message on a question from what it was `before` to other
 * words, as if the person had written them now, and holds it back no more.
 * Returns whether it could be changed, as {@link holdQuestion} does.
 */
export async function changeQuestionWords(run: Runner, key: QuestionKey, before: string, words: string, now: string): Promise<boolean> {
  const v = literal({ ...key, before, words, now })
  const [found] = await run(`BEGIN IMMEDIATE;
CREATE TEMP TABLE changing AS SELECT ${LAST_WORDS} AS place FROM questions WHERE ${isQuestion(v)} AND ${isChangeable(v)};
UPDATE questions SET held_until = NULL WHERE ${isQuestion(v)} AND EXISTS (SELECT 1 FROM changing);
UPDATE question_words SET words = json_extract(${v}, '$.words'), at = json_extract(${v}, '$.now')
WHERE project = json_extract(${v}, '$.project') AND question = json_extract(${v}, '$.id') AND place = (SELECT place FROM changing);
SELECT count(*) AS changed FROM changing;
COMMIT;`)

  return Number(found?.changed) > 0
}

/**
 * Closes a question for the person, who alone may. Returns whether it did: one
 * on which more was said than the `read` words that they saw stays open.
 */
export const closeQuestion = (run: Runner, key: QuestionKey, now: string, read = Number.MAX_SAFE_INTEGER): Promise<boolean> =>
  changeQuestion(
    run,
    key,
    { now, read },
    v => `closed_at = json_extract(${v}, '$.given.now') WHERE closed_at IS NULL AND ${LAST_WORDS} <= json_extract(${v}, '$.given.read')`,
  )

/**
 * Marks a question urgent, or takes that back. Returns whether that changed
 * it. One that becomes urgent counts as told to nobody, so that it goes to
 * the agent now, also where it was told of it at a pause. How much that was is
 * kept: an answer under way is to no more than that.
 */
export const markUrgent = (run: Runner, key: QuestionKey, isUrgent: boolean): Promise<boolean> =>
  changeQuestion(
    run,
    key,
    isUrgent,
    v => `is_urgent = json_extract(${v}, '$.given')${isUrgent ? ', told_to = NULL' : ''} WHERE is_urgent <> json_extract(${v}, '$.given')`,
  )

/**
 * The questions of a ledger session's project that wait for the agent, but for
 * one the person is changing, the topic, by ID, that the session is in, and
 * the names of the project's topics by ID.
 * `heldUntil` is when the first of those held back is let go at the latest, as
 * where the program they were changed in has ended: nothing is written then.
 */
export async function waitingQuestions(
  run: Runner,
  key: SessionKey,
): Promise<{ topic: string | null; names: ReadonlyMap<string, string>; questions: Question[]; heldUntil: string | null }> {
  const v = literal(key)
  const ofProject = `project = json_extract(${v}, '$.project') AND ${QUESTION_WAITS}`
  const [found] = await run(`SELECT (SELECT topic FROM sessions
    WHERE project = json_extract(${v}, '$.project') AND id = json_extract(${v}, '$.session')) AS own_topic,
  (SELECT json_group_object(id, name) FROM topics WHERE project = json_extract(${v}, '$.project')) AS topics,
  (SELECT MIN(held_until) FROM questions WHERE ${ofProject} AND ${QUESTION_IS_HELD}) AS held_until,
  (${questionsWhere(`${ofProject} AND NOT ${QUESTION_IS_HELD}`)}) AS waiting;`)

  return {
    topic: textOrNull(found?.own_topic),
    names: new Map(Object.entries(JSON.parse(String(found?.topics ?? '{}')) as Record<string, string>)),
    heldUntil: textOrNull(found?.held_until),
    questions: (JSON.parse(String(found?.waiting ?? '[]')) as Record<string, unknown>[]).map(toQuestion),
  }
}

/**
 * Notes the bead that a question became, from when on it waits no more until
 * the person writes again. Returns whether it had none before.
 */
export const giveQuestionBead = (run: Runner, key: QuestionKey, bead: string): Promise<boolean> =>
  changeQuestion(run, key, bead, v => `bead = json_extract(${v}, '$.given'), answered = ${LAST_WORDS} WHERE bead IS NULL`)

/**
 * Notes that the person has opened a question and seen this many of the words
 * said on it: one that came since is still new. Returns whether any of them
 * were.
 */
export const seeQuestion = (run: Runner, key: QuestionKey, read: number): Promise<boolean> =>
  changeQuestion(run, key, read, v => `seen = json_extract(${v}, '$.given') WHERE seen < json_extract(${v}, '$.given') AND ${QUESTION_IS_NEW}`)

/**
 * Gives the chat `sessionId` those of these questions, as they were read, that
 * wait and of which it was not told yet as they were read, and counts what was
 * read as told. One that was given to a chat since it was read is left to that: of
 * several that ask at once, one gets each. So is one that the person is
 * changing, or has changed since. Returns their IDs.
 */
export async function tellQuestions(
  run: Runner,
  project: string,
  read: readonly Pick<Question, 'id' | 'toldTo' | 'said'>[],
  sessionId: string,
): Promise<string[]> {
  if (read.length === 0) return []
  const v = literal({ project, read: read.map(({ id, toldTo, said }) => ({ id, toldTo, place: said.length, last: said.at(-1)?.words ?? null })), sessionId })
  const found = await run(`UPDATE questions SET told = json_extract(r.value, '$.place'), told_to = json_extract(${v}, '$.sessionId')
FROM json_each(${v}, '$.read') AS r
WHERE questions.project = json_extract(${v}, '$.project') AND questions.id = json_extract(r.value, '$.id')
  AND json_extract(r.value, '$.toldTo') IS questions.told_to AND ${QUESTION_WAITS}
  AND NOT ${QUESTION_IS_HELD} AND json_extract(r.value, '$.last') IS (SELECT w.words FROM question_words AS w
    WHERE w.project = questions.project AND w.question = questions.id AND w.place = json_extract(r.value, '$.place'))
  AND (told < json_extract(r.value, '$.place') OR told_to IS NOT json_extract(${v}, '$.sessionId'))
RETURNING questions.id AS id;`)
  const told = new Set(found.map(row => String(row.id)))

  return read.map(one => one.id).filter(id => told.has(id))
}

/** Has questions that the chat `sessionId` was to be given, and that did not reach it, count as told to nobody. */
export async function untellQuestions(run: Runner, project: string, ids: readonly string[], sessionId: string): Promise<void> {
  const v = literal({ project, ids, sessionId })
  await run(`UPDATE questions SET told_to = NULL WHERE project = json_extract(${v}, '$.project')
  AND told_to = json_extract(${v}, '$.sessionId') AND id IN (SELECT value FROM json_each(${v}, '$.ids'));`)
}
