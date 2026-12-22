/**
 * The database as a whole, against a real `sqlite3`: made, migrated from a
 * recorded database of each older schema, refused or opened when a newer
 * tool wrote it, and written by several sessions at once. Run with
 * `node --test integration/migrations.integration.ts`.
 */
import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  SCHEMA_VERSION,
  load,
  keepFirstPrompt,
  open,
  openDecision,
  rows,
  takeNotes,
} from '../hooks/store.ts'
import type { Runner } from '../hooks/store.ts'
import { LATER, NOW, ROOT, decision, fresh, itemsOf, link, ready } from './harness.ts'

/** The database's schema version. */
const versionOf = async (run: Runner): Promise<unknown> => rows(await run('PRAGMA user_version;'))[0]?.user_version

/**
 * The first schema, as the plugin wrote it before the tiers, holding two
 * Claude Code sessions' items: the database a migration starts from. Like
 * every database that schema opened, it is in WAL mode.
 */
const FIRST_SCHEMA = `
PRAGMA journal_mode = WAL;
CREATE TABLE projects (root TEXT PRIMARY KEY, remote TEXT, first_seen TEXT NOT NULL);
CREATE TABLE items (
  project TEXT NOT NULL REFERENCES projects(root), id TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('decision', 'bead')), title TEXT NOT NULL, status TEXT NOT NULL,
  options TEXT NOT NULL DEFAULT '[]', resolution TEXT, source TEXT NOT NULL, promoted_to TEXT,
  session_id TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL, settled_at TEXT,
  PRIMARY KEY (project, id)
);
CREATE TABLE events (
  seq INTEGER PRIMARY KEY, project TEXT NOT NULL, item_id TEXT NOT NULL, title TEXT NOT NULL,
  session_id TEXT NOT NULL, at TEXT NOT NULL, actor TEXT NOT NULL CHECK (actor IN ('agent', 'person', 'bd')),
  action TEXT NOT NULL, detail TEXT, delivered INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX events_waiting ON events (session_id, delivered);
INSERT INTO projects VALUES ('${ROOT}', NULL, '${NOW}');
INSERT INTO items (project, id, kind, title, status, source, session_id, created_at, updated_at)
VALUES ('${ROOT}', 'D-AAAA', 'decision', 'Old', 'open', 'tool', 'old-1', '${NOW}', '${NOW}'),
  ('${ROOT}', 'ws-a1', 'bead', 'Old bead', 'open', 'shell', 'old-1', '${LATER}', '${LATER}'),
  ('${ROOT}', 'D-BBBB', 'decision', 'Other', 'open', 'tool', 'old-2', '${LATER}', '${LATER}');
PRAGMA user_version = 1;
`

/**
 * The third schema, as the plugin wrote it before beads became tickets,
 * holding what its migration must carry over: beads open and closed, one of
 * them closed with no settled time; an open decision answered from the pane
 * and one promoted; and events, with gaps in their `seq` as pruning leaves,
 * by each actor, on an item, on a ledger session, on a bead since untracked,
 * and one waiting to be told to Claude.
 */
const THIRD_SCHEMA = `
PRAGMA journal_mode = WAL;
CREATE TABLE projects (
  root TEXT PRIMARY KEY,
  remote TEXT,
  first_seen TEXT NOT NULL
);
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
CREATE TABLE items (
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
CREATE TABLE events (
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
CREATE INDEX events_waiting ON events (session_id, delivered);
INSERT INTO projects VALUES ('${ROOT}', NULL, '${NOW}');
INSERT INTO sessions VALUES ('${ROOT}', 'S-0001', NULL, 'Oct 22', 'date', '${NOW}', 'the first prompt', '${NOW}', '${NOW}');
INSERT INTO session_links VALUES ('s1', '${ROOT}', 'S-0001', '${NOW}');
INSERT INTO items (project, id, ledger_session, kind, title, status, options, resolution, source, promoted_to, session_id,
  created_at, updated_at, settled_at)
VALUES
  ('${ROOT}', 'ws-a1', 'S-0001', 'bead', 'Open bead', 'in_progress', '[]', NULL, 'shell', NULL, 's1', '${NOW}', '${LATER}', NULL),
  ('${ROOT}', 'ws-b2', 'S-0001', 'bead', 'Closed bead', 'closed', '[]', NULL, 'shell', NULL, 's1', '${NOW}', '${LATER}', '${NOW}'),
  ('${ROOT}', 'ws-c3', 'S-0001', 'bead', 'Closed, unsettled', 'closed', '[]', NULL, 'shell', NULL, 's1', '${NOW}', '${LATER}', NULL),
  ('${ROOT}', 'D-AAAA', 'S-0001', 'decision', 'Which store?', 'open', '["SQLite","JSON"]', NULL, 'tool', NULL, 's1', '${NOW}', '${NOW}', NULL),
  ('${ROOT}', 'D-BBBB', 'S-0001', 'decision', 'Which key?', 'resolved', '[]', 'the ID', 'tool', 'ws-a1', 's1', '${NOW}', '${NOW}', '${NOW}');
INSERT INTO events (seq, project, item_id, title, session_id, at, actor, action, detail, delivered)
VALUES
  (3, '${ROOT}', 'ws-a1', 'Open bead', 's1', '${NOW}', 'bd', 'tracked', NULL, 0),
  (5, '${ROOT}', 'D-AAAA', 'Which store?', 's1', '${NOW}', 'agent', 'opened', NULL, 0),
  (6, '${ROOT}', 'D-AAAA', 'Which store?', 's1', '${NOW}', 'person', 'answered', 'SQLite', 1),
  (8, '${ROOT}', 'S-0001', 'Oct 22', 's1', '${NOW}', 'person', 'renamed', NULL, 1),
  (9, '${ROOT}', 'ws-d4', 'Untracked bead', 's1', '${NOW}', 'person', 'untracked', NULL, 1),
  (12, '${ROOT}', 'D-BBBB', 'Which key?', 's1', '${NOW}', 'person', 'promoted', 'ws-a1', 0);
PRAGMA user_version = 3;
`

// Opening must create the schema once and be safe to repeat, since every
// session opens the same file at start.
test('open creates the schema once and is idempotent', async () => {
  const run = fresh()
  await open(run)
  await open(run)
  assert.equal(await versionOf(run), SCHEMA_VERSION)
  assert.equal(rows(await run('PRAGMA journal_mode;'))[0]?.journal_mode, 'wal')
})

// A plugin older than the database must not read a schema it does not know.
test('a newer schema is refused', async () => {
  const run = fresh()
  await run(`PRAGMA user_version = ${SCHEMA_VERSION + 1};`)
  await assert.rejects(open(run), /schema/)
})

// A database from before the tiers keeps every item: each Claude Code
// session becomes a ledger session in Unsorted, already asked about a
// topic, and the session that wrote them still finds it through its link.
test('the first schema migrates, one ledger session per Claude Code session', async () => {
  const run = fresh()
  await run(FIRST_SCHEMA)
  await open(run)
  assert.equal(await versionOf(run), SCHEMA_VERSION)
  const ledger = await load(run)
  assert.equal(ledger.items.length, 3)
  assert.equal(ledger.sessions.length, 2)
  const first = ledger.sessions.find(session => session.id === ledger.items.find(item => item.id === 'D-AAAA')?.ledgerSession)
  assert.equal(first?.name, `Before topics · ${NOW.slice(0, 10)}`)
  assert.equal(first?.topic, null)
  assert.notEqual(first?.topicAskedAt, null)
  assert.equal(ledger.items.find(item => item.id === 'ws-a1')?.ledgerSession, first?.id)
  assert.equal(await link(run, 'old-1'), first?.id)
  await open(run)
  assert.equal((await load(run)).sessions.length, 2)
})

// The second schema had no opening prompt: it gains the column, empty,
// and keeps every session, link and item; two sessions racing to migrate
// both succeed.
test('the second schema migrates, keeping every session', async () => {
  const run = fresh()
  await run(THIRD_SCHEMA)
  await run('ALTER TABLE sessions DROP COLUMN first_prompt; PRAGMA user_version = 2;')
  await Promise.all([open(run), open(run)])
  assert.equal(await versionOf(run), SCHEMA_VERSION)
  const ledger = await load(run)
  assert.equal(ledger.sessions.length, 1)
  // Not on record, and not to be taken from the next prompt written in.
  assert.equal(ledger.sessions[0]?.firstPrompt, '')
  await keepFirstPrompt(run, { project: ROOT, session: 'S-0001' }, 'a later prompt', LATER)
  assert.equal((await load(run)).sessions[0]?.firstPrompt, '')
  assert.equal(ledger.items.length, 5)
  assert.equal(await link(run, 's1'), 'S-0001')
})

// The third schema knew beads only: every row is kept, each bead becoming a
// ticket of `bd`'s and each decision having no tracker. Whether an item is
// outstanding is read from its settled time alone afterward, so a bead
// closed without one must gain it or it would come back as open.
test('the third schema migrates, beads becoming tickets', async () => {
  const run = fresh()
  await run(THIRD_SCHEMA)
  await open(run)
  assert.equal(await versionOf(run), SCHEMA_VERSION)
  const ledger = await load(run)
  const byId = (id: string) => ledger.items.find(item => item.id === id)
  assert.equal(ledger.items.length, 5)
  const bead = {
    project: ROOT, tracker: 'bd', ledgerSession: 'S-0001', kind: 'ticket', url: null, source: 'shell', sessionId: 's1',
    createdAt: NOW, updatedAt: LATER, reportedAt: LATER, checkedAt: null,
  }
  assert.deepEqual(byId('ws-a1'), { ...bead, id: 'ws-a1', title: 'Open bead', status: 'in_progress', settledAt: null })
  assert.deepEqual(byId('ws-b2'), { ...bead, id: 'ws-b2', title: 'Closed bead', status: 'closed', settledAt: NOW })
  assert.deepEqual(byId('ws-c3'), { ...bead, id: 'ws-c3', title: 'Closed, unsettled', status: 'closed', settledAt: LATER })
  const answered = byId('D-AAAA')
  assert.equal(answered?.tracker, '')
  assert.deepEqual(answered?.kind === 'decision' ? answered.answer : null, { kind: 'option', option: 'SQLite', at: NOW })
  assert.equal(answered?.settledAt, null)
  const promoted = byId('D-BBBB')
  assert.deepEqual(promoted?.kind === 'decision' ? [promoted.promotedTo, promoted.resolution, promoted.settledAt] : null, ['ws-a1', 'the ID', NOW])
  assert.equal(ledger.sessions[0]?.firstPrompt, 'the first prompt')
  assert.equal(await link(run, 's1'), 'S-0001')

  assert.deepEqual(rows(await run('SELECT seq, tracker, item_id, actor, delivered FROM events ORDER BY seq;')), [
    { seq: 3, tracker: 'bd', item_id: 'ws-a1', actor: 'tracker', delivered: 0 },
    { seq: 5, tracker: '', item_id: 'D-AAAA', actor: 'agent', delivered: 0 },
    { seq: 6, tracker: '', item_id: 'D-AAAA', actor: 'person', delivered: 1 },
    { seq: 8, tracker: '', item_id: 'S-0001', actor: 'person', delivered: 1 },
    { seq: 9, tracker: 'bd', item_id: 'ws-d4', actor: 'person', delivered: 1 },
    { seq: 12, tracker: '', item_id: 'D-BBBB', actor: 'person', delivered: 0 },
  ])
  assert.deepEqual(await takeNotes(run, 's1'), [{ tracker: '', itemId: 'D-BBBB', title: 'Which key?', action: 'promoted', detail: 'ws-a1' }])
  assert.deepEqual(await takeNotes(run, 's1'), [])
})

// Several sessions may find the third schema at once: whichever migrates,
// the rest go on with what it made, and nothing is copied twice.
test('opens racing over the third schema all succeed', async () => {
  const run = fresh()
  await run(THIRD_SCHEMA)
  await Promise.all([open(run), open(run), open(run)])
  assert.equal(await versionOf(run), SCHEMA_VERSION)
  assert.equal((await load(run)).items.length, 5)
  assert.equal(rows(await run('SELECT seq FROM events;')).length, 6)
})

// A step that fails with no other session having made it is a real failure:
// it must be reported, and leave the older database whole.
test('a migration that fails is reported and changes nothing', async () => {
  const run = fresh()
  await run(THIRD_SCHEMA)
  await run('CREATE TABLE compatibility (in_the_way TEXT);')
  await assert.rejects(open(run), /already exists/)
  assert.equal(await versionOf(run), 3)
  assert.equal(rows(await run("SELECT id FROM items WHERE kind = 'bead';")).length, 3)
})

// Migrating goes on until the version is reached, so a database that takes
// every step and never shows one must end it, not hang the session's start.
test('a database whose version never moves is an error', async () => {
  await assert.rejects(open(async () => ''), /stayed at schema 0/)
})

// Tools updated separately share the file, so a newer database is opened
// when it says this version can still use it, its version left as it is,
// and refused, naming both versions, when it does not.
test('a newer database is opened only if it says this version can', async () => {
  const run = await ready()
  await run(`PRAGMA user_version = ${SCHEMA_VERSION + 1};`)
  await open(run)
  assert.equal(await versionOf(run), SCHEMA_VERSION + 1)
  await run(`UPDATE compatibility SET oldest_reader = ${SCHEMA_VERSION + 1};`)
  await assert.rejects(open(run), /the database has schema 5; this plugin reads 4/)
})

// A newer tool may record a kind this version does not know; shown as a
// decision it would be asked about and settled as one.
test('an item of an unknown kind is left out', async () => {
  const run = await ready()
  const session = await link(run)
  const id = await openDecision(run, decision(session), 'agent', NOW)
  await run(`INSERT INTO items (project, id, ledger_session, kind, title, status, source, session_id, created_at, updated_at)
VALUES ('${ROOT}', 'M-1', '${session}', 'milestone', 'Later', 'open', 'tool', 's1', '${NOW}', '${NOW}');`)
  assert.deepEqual((await itemsOf(run)).map(item => item.id), [id])
})

// Two sessions starting at once may both find the old schema; the second
// to migrate must succeed without migrating twice.
test('two opens racing over the first schema both succeed', async () => {
  const run = fresh()
  await run(FIRST_SCHEMA)
  await Promise.all([open(run), open(run)])
  assert.equal((await load(run)).sessions.length, 2)
})

// Parallel sessions write the same file; WAL and the busy timeout must
// serialize them without losing a write.
test('concurrent writers all land', async () => {
  const run = await ready()
  const session = await link(run)
  const ids = await Promise.all(
    Array.from({ length: 20 }, (_, i) => openDecision(run, decision(session, { title: `D${i}`, sessionId: `s${i}` }), 'agent', NOW)),
  )
  assert.equal(new Set(ids).size, 20)
  assert.equal((await itemsOf(run)).length, 20)
})
