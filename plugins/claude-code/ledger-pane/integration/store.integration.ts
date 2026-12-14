/**
 * The store's statements against a real `sqlite3`, which the plugin's own
 * test runner cannot reach: it answers `$.process.run` with stand-ins.
 * Run with `node --test integration/store.integration.ts` (Node 23.6 or later,
 * which runs TypeScript directly). Each test gets a fresh database in a
 * temporary directory. The folder is outside the plugin's tsconfig, whose
 * types are the hooks runtime's, not Node's.
 */
import assert from 'node:assert/strict'
import { execFile } from 'node:child_process'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { after, test } from 'node:test'

import {
  LedgerDbError,
  PRELUDE,
  SCHEMA_VERSION,
  archiveTopic,
  attachSession,
  changeDecision,
  clearItem,
  clearTier,
  continueSession,
  editDecision,
  ensureProject,
  findOrCreateTopic,
  linkSession,
  load,
  logAnswer,
  markTopicAsked,
  mergeTopic,
  moveItem,
  moveItemToNewSession,
  keepFirstPrompt,
  open,
  openDecision,
  prune,
  refreshBeads,
  renameSession,
  renameTopic,
  rows,
  takeNotes,
  trackBead,
  trackedBeads,
  untrack,
} from '../hooks/store.ts'
import type { NewDecision, Runner } from '../hooks/store.ts'

const dirs: string[] = []
after(() => dirs.forEach(dir => rmSync(dir, { recursive: true, force: true })))

/** A runner over a new database, as the plugin's runner is over the real one. */
function fresh(): Runner {
  const dir = mkdtempSync(join(tmpdir(), 'ledger-store-'))
  dirs.push(dir)
  const db = join(dir, 'ledger.db')

  return sql =>
    new Promise((resolve, reject) => {
      const child = execFile('sqlite3', ['-bail', '-json', db], (error, stdout, stderr) =>
        error === null ? resolve(stdout) : reject(new LedgerDbError(stderr.trim() || error.message)),
      )
      child.stdin?.end(PRELUDE + sql)
    })
}

const NOW = '2026-10-22T12:00:00.000Z'
const LATER = '2026-10-23T12:00:00.000Z'
const ROOT = '/work/project'

/** A database opened and holding the one project the tests use. */
async function ready(): Promise<Runner> {
  const run = fresh()
  await open(run)
  await ensureProject(run, ROOT, null, NOW)
  return run
}

/** Links a Claude Code session to a new ledger session in Unsorted and returns that ledger session's ID. */
const link = (run: Runner, claudeSession = 's1', topic: string | null = null): Promise<string> =>
  linkSession(run, { project: ROOT, claudeSession, name: 'Oct 22', topic }, NOW)

/** Every item of the project the tests use. */
const itemsOf = async (run: Runner) => (await load(run)).items.filter(item => item.project === ROOT)

/** A decision in the ledger session `ledgerSession`, with every field filled in. */
const decision = (ledgerSession: string, overrides: Partial<NewDecision> = {}): NewDecision => ({
  project: ROOT,
  ledgerSession,
  title: 'Which store?',
  options: ['SQLite', 'JSON'],
  source: 'tool',
  sessionId: 's1',
  status: 'open',
  resolution: null,
  ...overrides,
})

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

// Opening must create the schema once and be safe to repeat, since every
// session opens the same file at start.
test('open creates the schema once and is idempotent', async () => {
  const run = fresh()
  await open(run)
  await open(run)
  assert.equal(rows(await run('PRAGMA user_version;'))[0]?.user_version, SCHEMA_VERSION)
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
  assert.equal(rows(await run('PRAGMA user_version;'))[0]?.user_version, SCHEMA_VERSION)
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
  const run = await ready()
  const session = await link(run, 's1')
  await openDecision(run, decision(session), 'agent', NOW)
  await run('ALTER TABLE sessions DROP COLUMN first_prompt; PRAGMA user_version = 2;')
  await Promise.all([open(run), open(run)])
  assert.equal(rows(await run('PRAGMA user_version;'))[0]?.user_version, SCHEMA_VERSION)
  const ledger = await load(run)
  assert.equal(ledger.sessions.length, 1)
  // Not on record, and not to be taken from the next prompt written in.
  assert.equal(ledger.sessions[0]?.firstPrompt, '')
  await keepFirstPrompt(run, { project: ROOT, session }, 'a later prompt', LATER)
  assert.equal((await load(run)).sessions[0]?.firstPrompt, '')
  assert.equal(ledger.items.length, 1)
  assert.equal(await link(run, 's1'), session)
})

// Two sessions starting at once may both find the old schema; the second
// to migrate must succeed without migrating twice.
test('two opens racing over the first schema both succeed', async () => {
  const run = fresh()
  await run(FIRST_SCHEMA)
  await Promise.all([open(run), open(run)])
  assert.equal((await load(run)).sessions.length, 2)
})

// A Claude Code session finds the ledger session it was linked to (a
// resume keeps its ID), and a new one gets a ledger session of its own.
test('linking is stable per Claude Code session', async () => {
  const run = await ready()
  const first = await link(run, 's1')
  assert.match(first, /^S-[0-9A-HJKMNP-TV-Z]{4}$/)
  assert.equal(await link(run, 's1'), first)
  assert.notEqual(await link(run, 's2'), first)
  assert.equal((await load(run)).sessions.length, 2)
})

// The opening prompt is kept whole, once: a later prompt never replaces
// it, and it never renames the session, whose name stays the date until
// the person gives one.
test('a ledger session keeps its first prompt, whole, and its own name', async () => {
  const run = await ready()
  const session = await link(run)
  const key = { project: ROOT, session }
  const long = `first line\n\n${'a long prompt '.repeat(100)}`
  await keepFirstPrompt(run, key, long, NOW)
  await keepFirstPrompt(run, key, 'second', NOW)
  const [kept] = (await load(run)).sessions
  assert.equal(kept?.firstPrompt, long)
  assert.equal(kept?.name, 'Oct 22')
  await renameSession(run, key, 'Mine', 's1', NOW)
  await markTopicAsked(run, key, LATER)
  const [named] = (await load(run)).sessions
  assert.equal(named?.name, 'Mine')
  assert.equal(named?.nameSource, 'person')
  assert.equal(named?.topicAskedAt, LATER)
})

// A topic named again in another case is the same topic, so the topic
// question and the pane never make near-duplicates; quotes and separators
// in a name round-trip.
test('topics are found by name without regard to case', async () => {
  const run = await ready()
  const name = `it's "the parser"; DROP TABLE topics; --`
  const made = await findOrCreateTopic(run, ROOT, name, 's1', NOW)
  assert.equal(made.isNew, true)
  const again = await findOrCreateTopic(run, ROOT, name.toUpperCase(), 's1', NOW)
  assert.deepEqual(again, { id: made.id, isNew: false })
  assert.equal((await load(run)).topics[0]?.name, name)
  assert.deepEqual(await takeNotes(run, 's1'), [{ itemId: made.id, title: name, action: 'created', detail: null }])
})

// Attaching moves the session and so every item in it, and tells Claude
// which topic; a rename may not take another topic's name.
test('sessions attach to topics, and topic names stay unique', async () => {
  const run = await ready()
  const session = await link(run)
  const id = await openDecision(run, decision(session), 'agent', NOW)
  const parser = await findOrCreateTopic(run, ROOT, 'Parser', 's1', NOW)
  const lexer = await findOrCreateTopic(run, ROOT, 'Lexer', 's1', NOW)
  await takeNotes(run, 's1')
  await attachSession(run, { project: ROOT, session }, parser.id, 's1', LATER)
  const ledger = await load(run)
  assert.equal(ledger.sessions[0]?.topic, parser.id)
  assert.equal(ledger.items.find(item => item.id === id)?.ledgerSession, session)
  assert.equal(ledger.topics.find(topic => topic.id === parser.id)?.updatedAt, LATER)
  assert.deepEqual(await takeNotes(run, 's1'), [{ itemId: session, title: 'Oct 22', action: 'attached', detail: 'Parser' }])
  assert.equal(await renameTopic(run, { project: ROOT, topic: lexer.id }, 'PARSER', 's1', NOW), false)
  assert.equal(await renameTopic(run, { project: ROOT, topic: lexer.id }, 'Tokens', 's1', NOW), true)
  await attachSession(run, { project: ROOT, session }, null, 's1', LATER)
  assert.equal((await load(run)).sessions[0]?.topic, null)
})

// A merge leaves every session of the source in the target and no source
// behind; archiving changes only the topic.
test('topics merge and archive', async () => {
  const run = await ready()
  const a = await link(run, 's1')
  const b = await link(run, 's2')
  const source = await findOrCreateTopic(run, ROOT, 'Old', 's1', NOW)
  const target = await findOrCreateTopic(run, ROOT, 'New', 's1', NOW)
  await attachSession(run, { project: ROOT, session: a }, source.id, 's1', NOW)
  await attachSession(run, { project: ROOT, session: b }, source.id, 's1', NOW)
  await takeNotes(run, 's1')
  await mergeTopic(run, { project: ROOT, topic: source.id }, target.id, 's1', LATER)
  let ledger = await load(run)
  assert.deepEqual(ledger.topics.map(topic => topic.id), [target.id])
  assert.deepEqual(ledger.sessions.map(session => session.topic), [target.id, target.id])
  assert.deepEqual(await takeNotes(run, 's1'), [{ itemId: source.id, title: 'Old', action: 'merged', detail: 'New' }])
  await archiveTopic(run, { project: ROOT, topic: target.id }, true, 's1', LATER)
  ledger = await load(run)
  assert.equal(ledger.topics[0]?.archivedAt, LATER)
  assert.equal(ledger.sessions.length, 2)
  await archiveTopic(run, { project: ROOT, topic: target.id }, false, 's1', LATER)
  assert.equal((await load(run)).topics[0]?.archivedAt, null)
})

// Continuing an earlier ledger session moves what this session captured
// into it, relinks this session there, and leaves no empty session behind.
test('a session continues an earlier ledger session', async () => {
  const run = await ready()
  const earlier = await link(run, 'old')
  const mine = await link(run, 's1')
  const id = await openDecision(run, decision(mine), 'agent', NOW)
  await continueSession(run, ROOT, mine, earlier, 's1', LATER)
  const ledger = await load(run)
  assert.deepEqual(ledger.sessions.map(session => session.id), [earlier])
  assert.equal(ledger.items.find(item => item.id === id)?.ledgerSession, earlier)
  assert.equal(await link(run, 's1'), earlier)
  assert.equal(await link(run, 'old'), earlier)
})

// Clearing deletes exactly the tier asked for and what is beneath it,
// drops the changes waiting about it for one note naming the clear, and
// leaves the rest of the project alone.
// One settled item can be cleared on its own: its row and its events go,
// one note tells Claude, and the rest of its session stays. An outstanding
// item is not cleared: dropping or untracking is how one is let go.
test('clearing one settled item', async () => {
  const run = await ready()
  const session = await link(run, 's1')
  await trackBead(run, { project: ROOT, session }, { id: 'ws-c1', title: 'Closed one', status: 'open' }, 's1', NOW)
  await trackBead(run, { project: ROOT, session }, { id: 'ws-o1', title: 'Open one', status: 'open' }, 's1', NOW)
  await refreshBeads(run, ROOT, [{ id: 'ws-c1', title: 'Closed one', status: 'closed' }], [], NOW)
  const resolved = await openDecision(run, decision(session, { status: 'resolved', resolution: 'x' }), 'agent', NOW)

  assert.equal(await clearItem(run, { project: ROOT, id: 'ws-o1' }, 's2', LATER), false)
  assert.equal(await clearItem(run, { project: ROOT, id: 'ws-c1' }, 's2', LATER), true)
  assert.equal(await clearItem(run, { project: ROOT, id: resolved }, 's2', LATER), true)
  assert.deepEqual((await itemsOf(run)).map(item => item.id), ['ws-o1'])
  const left = rows(await run("SELECT item_id, action, detail FROM events WHERE item_id IN ('ws-c1', 'ws-o1') ORDER BY seq;"))
  assert.deepEqual(left, [
    { item_id: 'ws-o1', action: 'tracked', detail: null },
    { item_id: 'ws-c1', action: 'cleared', detail: 'item' },
  ])
  assert.deepEqual(
    (await takeNotes(run, 's2')).map(note => [note.itemId, note.action, note.detail]),
    [
      ['ws-c1', 'cleared', 'item'],
      [resolved, 'cleared', 'item'],
    ],
  )
  assert.equal(await clearItem(run, { project: ROOT, id: 'ws-c1' }, 's2', LATER), false)
})

test('clearing a session, a topic and a project', async () => {
  const run = await ready()
  const kept = await link(run, 's0')
  const a = await link(run, 's1')
  const b = await link(run, 's2')
  const topic = await findOrCreateTopic(run, ROOT, 'Parser', 's0', NOW)
  await attachSession(run, { project: ROOT, session: b }, topic.id, 's0', NOW)
  const keptId = await openDecision(run, decision(kept), 'agent', NOW)
  const doomed = await openDecision(run, decision(a), 'agent', NOW)
  await trackBead(run, { project: ROOT, session: b }, { id: 'ws-b1', title: 'B', status: 'open' }, 's1', NOW)
  await changeDecision(run, { project: ROOT, id: doomed }, { status: 'dropped', resolution: null }, 'person', 'dropped', 's1', NOW)
  await takeNotes(run, 's0')
  await takeNotes(run, 's2')

  await clearTier(run, { tier: 'session', project: ROOT, session: a }, 'Oct 22', 's1', LATER)
  let ledger = await load(run)
  assert.deepEqual(ledger.items.map(item => item.id).sort(), [keptId, 'ws-b1'].sort())
  assert.equal(ledger.sessions.some(session => session.id === a), false)
  assert.deepEqual(await takeNotes(run, 's1'), [{ itemId: a, title: 'Oct 22', action: 'cleared', detail: 'session' }])
  assert.notEqual(await link(run, 's1'), a)

  await clearTier(run, { tier: 'topic', project: ROOT, topic: topic.id }, 'Parser', 's1', LATER)
  ledger = await load(run)
  assert.deepEqual(ledger.items.map(item => item.id), [keptId])
  assert.deepEqual(ledger.topics, [])

  await clearTier(run, { tier: 'project', project: ROOT }, 'project', 's1', LATER)
  ledger = await load(run)
  assert.deepEqual(ledger, { items: [], topics: [], sessions: [] })
  assert.deepEqual(rows(await run('SELECT root FROM projects;')), [])
})

// User text reaches SQL only inside a JSON literal; quotes, statement
// separators and control characters must come back byte for byte. A NUL,
// which sqlite3 would end the text at, comes back as U+FFFD with the rest
// of the text intact.
test('hostile text round-trips unchanged', async () => {
  const run = await ready()
  const session = await link(run)
  const title = `it's "quoted"; DROP TABLE items; -- \\ back\nslash\t✓ \\u0000 \u0000 end`
  await openDecision(run, decision(session, { title, options: ["a'b", 'c;d'] }), 'agent', NOW)
  const [item] = await itemsOf(run)
  assert.equal(item?.title, title.replace('\u0000', '�'))
  assert.deepEqual(item?.kind === 'decision' ? item.options : null, ["a'b", 'c;d'])
  await renameSession(run, { project: ROOT, session }, title, 's1', NOW)
  assert.equal((await load(run)).sessions[0]?.name, title.replace('\u0000', '�'))
})

// A decision's standing moves open → resolved → open, and settledAt follows
// it, since the pane groups by it.
test('a decision resolves and reopens', async () => {
  const run = await ready()
  const id = await openDecision(run, decision(await link(run)), 'agent', NOW)
  assert.match(id, /^D-[0-9A-HJKMNP-TV-Z]{4}$/)
  assert.equal(await changeDecision(run, { project: ROOT, id }, { status: 'resolved', resolution: 'SQLite' }, 'person', 'resolved', 's1', LATER), true)
  let [item] = await itemsOf(run)
  assert.equal(item?.status, 'resolved')
  assert.equal(item?.settledAt, LATER)
  await changeDecision(run, { project: ROOT, id }, { status: 'open', resolution: null }, 'person', 'reopened', 's1', LATER)
  ;[item] = await itemsOf(run)
  assert.equal(item?.settledAt, null)
})

// Claude may name a decision that does not exist; that must be reported,
// and must leave no event behind to be told back to it.
test('changing a missing decision reports false and records nothing', async () => {
  const run = await ready()
  const changed = await changeDecision(run, { project: ROOT, id: 'D-ZZZZ' }, { status: 'dropped', resolution: null }, 'person', 'dropped', 's1', NOW)
  assert.equal(changed, false)
  assert.deepEqual(await takeNotes(run, 's1'), [])
})

// An answer sent from the pane, an option or a reply with hostile text, is
// shown, the latest one, while the decision is open; it is never told to Claude again as a note, since it
// reached Claude as a prompt; and a settled or missing decision takes none.
test('answers are recorded, the latest shown while open, never as notes', async () => {
  const run = await ready()
  const id = await openDecision(run, decision(await link(run)), 'agent', NOW)
  assert.equal(await logAnswer(run, { project: ROOT, id }, { kind: 'option', option: 'JSON' }, 's1', NOW), true)
  let [item] = await itemsOf(run)
  assert.deepEqual(item?.kind === 'decision' ? item.answer : undefined, { kind: 'option', option: 'JSON', at: NOW })
  const reply = "neither: it's 'both'\nfor now"
  assert.equal(await logAnswer(run, { project: ROOT, id }, { kind: 'reply', text: reply }, 's1', LATER), true)
  ;[item] = await itemsOf(run)
  assert.deepEqual(item?.kind === 'decision' ? item.answer : undefined, { kind: 'reply', text: reply, at: LATER })
  assert.equal(item?.status, 'open')
  assert.deepEqual(await takeNotes(run, 's1'), [])

  await changeDecision(run, { project: ROOT, id }, { status: 'resolved', resolution: 'JSON' }, 'agent', 'resolved', 's1', LATER)
  ;[item] = await itemsOf(run)
  assert.deepEqual(item?.kind === 'decision' ? item.answer : undefined, null)
  assert.equal(await logAnswer(run, { project: ROOT, id }, { kind: 'option', option: 'SQLite' }, 's1', LATER), false)
  assert.equal(await logAnswer(run, { project: ROOT, id: 'D-ZZZZ' }, { kind: 'option', option: 'SQLite' }, 's1', LATER), false)
})

// Beads keep bd's status; a bead bd no longer finds becomes gone and stops
// being asked about. A bead is tracked once per project, in the ledger
// session that first captured it.
// An edit keeps the ID and keeps the old wording in its event; an answer
// sent before it is superseded, one sent after it is shown; a settled,
// missing or no-op edit changes nothing.
test('an open decision is edited in place', async () => {
  const run = await ready()
  const session = await link(run)
  const id = await openDecision(run, decision(session, { title: 'Which store?', options: ['SQLite', 'JSON'] }), 'agent', NOW)
  const key = { project: ROOT, id }
  await logAnswer(run, key, { kind: 'option', option: 'JSON' }, 's1', NOW)

  assert.equal(await editDecision(run, key, { title: "Which store, 'now'?", options: null }, 's1', LATER), 'edited')
  let item = (await load(run)).items.find(one => one.id === id)
  assert.equal(item?.kind, 'decision')
  if (item?.kind !== 'decision') return
  assert.equal(item.title, "Which store, 'now'?")
  assert.deepEqual(item.options, ['SQLite', 'JSON'])
  assert.equal(item.editedAt, LATER)
  assert.equal(item.answer, null)
  const [event] = rows(await run(`SELECT title, actor, detail FROM events WHERE item_id = '${id}' AND action = 'edited';`))
  assert.deepEqual(event, {
    title: "Which store, 'now'?",
    actor: 'agent',
    detail: JSON.stringify({ title: 'Which store?', options: ['SQLite', 'JSON'] }),
  })

  assert.equal(await editDecision(run, key, { title: null, options: [] }, 's1', LATER), 'edited')
  assert.equal(await editDecision(run, key, { title: "Which store, 'now'?", options: [] }, 's1', LATER), 'unchanged')
  await logAnswer(run, key, { kind: 'reply', text: 'sideways' }, 's1', LATER)
  item = (await load(run)).items.find(one => one.id === id)
  assert.deepEqual(item?.kind === 'decision' ? [item.options, item.answer?.kind] : null, [[], 'reply'])

  assert.equal(await editDecision(run, { project: ROOT, id: 'D-ZZZZ' }, { title: 'x', options: null }, 's1', LATER), 'missing')
  await changeDecision(run, key, { status: 'resolved', resolution: 'x' }, 'agent', 'resolved', 's1', LATER)
  assert.equal(await editDecision(run, key, { title: 'x', options: null }, 's1', LATER), 'settled')
  assert.equal(rows(await run(`SELECT 1 FROM events WHERE item_id = '${id}' AND action = 'edited';`)).length, 2)
})

test('beads are tracked once and refreshed from bd', async () => {
  const run = await ready()
  const first = { project: ROOT, session: await link(run, 's1') }
  const second = { project: ROOT, session: await link(run, 's2') }
  await trackBead(run, first, { id: 'ws-a1', title: 'First', status: 'open' }, 's1', NOW)
  await trackBead(run, second, { id: 'ws-a1', title: 'Duplicate', status: 'open' }, 's2', NOW)
  await trackBead(run, first, { id: 'ws-b2.1', title: 'Child', status: 'open' }, 's1', NOW)
  await refreshBeads(run, ROOT, [{ id: 'ws-a1', title: 'First, renamed', status: 'closed' }], ['ws-b2.1'], LATER)
  const items = await itemsOf(run)
  const tracked = items.find(item => item.id === 'ws-a1')
  assert.equal(items.length, 2)
  assert.equal(tracked?.title, 'First, renamed')
  assert.equal(tracked?.ledgerSession, first.session)
  assert.equal(tracked?.settledAt, LATER)
  assert.equal(items.find(item => item.id === 'ws-b2.1')?.status, 'gone')
  assert.deepEqual(await trackedBeads(run, ROOT), ['ws-a1'])
})

// Only the person's changes are told to Claude, only in the session they
// were made in, and each only once.
test('notes are the person’s, per session, delivered once', async () => {
  const run = await ready()
  const session = await link(run)
  const id = await openDecision(run, decision(session), 'agent', NOW)
  await changeDecision(run, { project: ROOT, id }, { status: 'resolved', resolution: 'SQLite' }, 'person', 'resolved', 's1', NOW)
  await trackBead(run, { project: ROOT, session }, { id: 'ws-c3', title: 'Bead', status: 'open' }, 's1', NOW)
  await untrack(run, { project: ROOT, id: 'ws-c3' }, 'Bead', 's2', NOW)
  assert.deepEqual(await takeNotes(run, 's1'), [{ itemId: id, title: 'Which store?', action: 'resolved', detail: 'SQLite' }])
  assert.deepEqual(await takeNotes(run, 's1'), [])
  assert.deepEqual(await takeNotes(run, 's2'), [{ itemId: 'ws-c3', title: 'Bead', action: 'untracked', detail: null }])
  assert.equal((await itemsOf(run)).length, 1)
})

// Pruning keeps every outstanding item however old, and removes a ledger
// session left empty, except the one this session writes to; topics are
// the person's and are never pruned.
test('prune removes old settled items and empty sessions only', async () => {
  const run = await ready()
  const session = await link(run, 's1')
  const empty = await link(run, 's2')
  const mine = await link(run, 's3')
  await findOrCreateTopic(run, ROOT, 'Kept', 's1', NOW)
  const settled = await openDecision(run, decision(session, { status: 'resolved', resolution: 'x' }), 'agent', NOW)
  const outstanding = await openDecision(run, decision(session), 'agent', NOW)
  await prune(run, LATER, { project: ROOT, session: mine })
  const ledger = await load(run)
  assert.deepEqual(ledger.items.map(item => item.id), [outstanding])
  assert.notEqual(settled, outstanding)
  assert.deepEqual(ledger.sessions.map(one => one.id).sort(), [session, mine].sort())
  assert.equal(ledger.sessions.some(one => one.id === empty), false)
  assert.equal(ledger.topics.length, 1)
})

// A project left with nothing (a desktop spare's folder, linked and never
// used) is pruned once old; one with a session or a topic is kept, and so
// is an empty one newer than the cutoff, which another session may be
// about to link a ledger session to.
test('prune removes old empty projects only', async () => {
  const run = await ready()
  const spare = '/home/pat/.claude/spares/spare-1'
  const fresh = '/work/new'
  const topical = '/work/topical'
  await ensureProject(run, spare, null, NOW)
  await ensureProject(run, fresh, null, LATER)
  await ensureProject(run, topical, null, NOW)
  await findOrCreateTopic(run, topical, 'Kept', 's1', NOW)
  await linkSession(run, { project: spare, claudeSession: 's9', name: 'Oct 22', topic: null }, NOW)
  const mine = await link(run, 's1')
  await prune(run, LATER, { project: ROOT, session: mine })
  const roots = rows(await run('SELECT root FROM projects ORDER BY root;')).map(row => String(row.root))
  assert.deepEqual(roots, [ROOT, fresh, topical].sort())
})

// Moving an item changes only where it is filed: who recorded it and when
// stay, so it still reads as carried over where it was. The move waits as
// a note naming the target and its topic; a move to where it already is,
// or out of its project, writes nothing.
test('an item moves into another session, keeping who recorded it', async () => {
  const run = await ready()
  const from = await link(run, 's1')
  const parser = await findOrCreateTopic(run, ROOT, 'Parser', 's0', NOW)
  const into = await link(run, 's2', parser.id)
  const id = await openDecision(run, decision(from, { sessionId: 's1' }), 'agent', NOW)

  assert.equal(await moveItem(run, { project: ROOT, id }, { project: ROOT, session: into }, 's3', LATER), true)
  const moved = (await itemsOf(run)).find(item => item.id === id)
  assert.equal(moved?.ledgerSession, into)
  assert.equal(moved?.sessionId, 's1')
  assert.equal(moved?.source, 'tool')
  assert.equal(moved?.createdAt, NOW)
  assert.equal(moved?.updatedAt, LATER)
  const notes = await takeNotes(run, 's3')
  assert.deepEqual(notes, [{ itemId: id, title: 'Which store?', action: 'moved', detail: `${into} (Oct 22) in topic "Parser"` }])

  assert.equal(await moveItem(run, { project: ROOT, id }, { project: ROOT, session: into }, 's3', LATER), false)
  assert.equal(await moveItem(run, { project: ROOT, id }, { project: '/work/other', session: from }, 's3', LATER), false)
  assert.equal(await moveItem(run, { project: ROOT, id }, { project: ROOT, session: 'S-NONE' }, 's3', LATER), false)
  assert.deepEqual(await takeNotes(run, 's3'), [])
  assert.equal((await itemsOf(run)).find(item => item.id === id)?.ledgerSession, into)
})

// A topic, or Unsorted, is a target too: the item gets a ledger session of
// its own there, named as the pane names it and not asked about a topic.
test('an item moved to a topic gets a new session there', async () => {
  const run = await ready()
  const from = await link(run, 's1')
  const parser = await findOrCreateTopic(run, ROOT, 'Parser', 's0', NOW)
  const id = await openDecision(run, decision(from), 'agent', NOW)

  const made = await moveItemToNewSession(run, { project: ROOT, id }, parser.id, 'Oct 23 · Which store?', 's3', LATER)
  assert.notEqual(made, null)
  const ledger = await load(run)
  const session = ledger.sessions.find(one => one.project === ROOT && one.id === made)
  assert.equal(session?.topic, parser.id)
  assert.equal(session?.name, 'Oct 23 · Which store?')
  assert.equal(session?.nameSource, 'prompt')
  assert.equal(session?.topicAskedAt, LATER)
  assert.equal(ledger.items.find(item => item.id === id)?.ledgerSession, made)
  assert.equal((await takeNotes(run, 's3'))[0]?.detail, `${made} (Oct 23 · Which store?) in topic "Parser"`)

  const unsorted = await moveItemToNewSession(run, { project: ROOT, id }, null, 'Oct 23 · Which store?', 's3', LATER)
  assert.equal((await takeNotes(run, 's3'))[0]?.detail, `${unsorted} (Oct 23 · Which store?) in Unsorted`)
  assert.equal(await moveItemToNewSession(run, { project: ROOT, id: 'D-NONE' }, null, 'x', 's3', LATER), null)
  assert.equal((await load(run)).sessions.some(one => one.name === 'x'), false)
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
