/**
 * The database as a whole, against the ledger's own program: made, migrated from a
 * recorded database of each older schema, refused or opened when a newer
 * tool wrote it, and written by several sessions at once. Run with
 * `node --test integration/migrations.integration.ts`.
 */
import { assert, join, spawnSync, test } from 'testing'

import {
  LedgerDbError,
  SCHEMA_VERSION,
  ensureProject,
  load,
  keepFirstPrompt,
  open,
  openDecision,
  putQuestion,
  takeNotes,
} from '../hooks/store.ts'
import type { Runner } from '../hooks/store.ts'
import { LATER, NOW, ROOT, decision, execute, fresh, freshFolder, itemsOf, link, ready, runnerOf } from './harness.ts'
import { FIRST_SCHEMA, THIRD_SCHEMA } from './schemas.ts'

/** The database's schema version. */
const versionOf = async (run: Runner): Promise<unknown> => (await run('PRAGMA user_version;'))[0]?.user_version

// Opening must create the schema once and be safe to repeat, since every
// session opens the same file at start.
test('open creates the schema once and is idempotent', async () => {
  const run = fresh()
  await open(run)
  await open(run)
  assert.equal(await versionOf(run), SCHEMA_VERSION)
  assert.equal((await run('PRAGMA journal_mode;'))[0]?.journal_mode, 'wal')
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

  assert.deepEqual(await run('SELECT seq, tracker, item_id, actor, delivered FROM events ORDER BY seq;'), [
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
  assert.equal((await run('SELECT seq FROM events;')).length, 6)
})

/**
 * Whether these are the versions that several opens at once may have copied of
 * a ledger of schema `first`: that one, and for an open that comes between two
 * steps of another, what it then finds.
 */
const areCopiesOf = (copied: readonly number[], first: number): boolean =>
  copied.includes(first) && copied.every(version => version >= first && version < SCHEMA_VERSION)

// The steps after the fourth schema only add, and an older version goes on
// using the ledger: nothing that was there may change, in any row.
test('the fourth schema migrates, every row as it was', async () => {
  const run = fresh()
  await run(THIRD_SCHEMA)
  await open(run)
  await run('DROP TABLE question_words; DROP TABLE questions; DROP TABLE held_answers; DROP TABLE batch; DROP INDEX events_of; ALTER TABLE events DROP COLUMN is_from_pane; PRAGMA user_version = 4;')
  const all = async () => {
    const rows: Record<string, unknown> = {}
    for (const table of ['projects', 'topics', 'sessions', 'session_links', 'items', 'events', 'compatibility']) rows[table] = await run(`SELECT * FROM ${table};`)
    return rows
  }
  const before = await all()
  const copied: number[] = []
  await Promise.all(Array.from({ length: 6 }, () => open(run, async version => void copied.push(version))))
  assert.equal(await versionOf(run), SCHEMA_VERSION)
  assert.ok(areCopiesOf(copied, 4), String(copied))
  const events = (before.events as object[]).map(row => ({ ...row, is_from_pane: 0 }))
  assert.deepEqual(await all(), { ...before, events })
  assert.deepEqual((await load(run)).batch, { isOn: false, held: 0 })
})

// The released version made this one, and its answers held must stay so.
test('the fifth schema migrates, once, after a copy', async () => {
  const run = await ready()
  await run("DROP TABLE question_words; DROP TABLE questions; UPDATE batch SET is_on = 1; PRAGMA user_version = 5;")
  const copied: number[] = []
  await Promise.all(Array.from({ length: 4 }, () => open(run, async version => void copied.push(version))))
  assert.equal(await versionOf(run), SCHEMA_VERSION)
  assert.ok(areCopiesOf(copied, 5), String(copied))
  const { batch, questions } = await load(run)
  assert.deepEqual([batch.isOn, questions], [true, []])
})

// What the person had put down stays, and is held back from nobody.
test('the sixth schema migrates, once, after a copy', async () => {
  const run = await ready()
  const id = await putQuestion(run, { project: '/work/app', topic: null, words: 'Why?', isUrgent: false }, NOW)
  await run('ALTER TABLE questions DROP COLUMN chat; ALTER TABLE questions DROP COLUMN held_until; PRAGMA user_version = 6;')
  const copied: number[] = []
  await Promise.all(Array.from({ length: 4 }, () => open(run, async version => void copied.push(version))))
  assert.equal(await versionOf(run), SCHEMA_VERSION)
  assert.ok(areCopiesOf(copied, 6), String(copied))
  assert.deepEqual((await load(run)).questions.map(one => [one.id, one.isHeld]), [[id, false]])
})

// What waited goes on going by its topic.
test('the seventh schema migrates, once, after a copy', async () => {
  const run = await ready()
  const id = await putQuestion(run, { project: '/work/app', topic: null, words: 'Why?', isUrgent: false }, NOW)
  await run('ALTER TABLE questions DROP COLUMN chat; PRAGMA user_version = 7;')
  const copied: number[] = []
  await Promise.all(Array.from({ length: 4 }, () => open(run, async version => void copied.push(version))))
  assert.equal(await versionOf(run), SCHEMA_VERSION)
  assert.ok(areCopiesOf(copied, 7), String(copied))
  assert.deepEqual((await load(run)).questions.map(one => [one.id, one.chat]), [[id, null]])
})

// A step that fails with no other session having made it is a real failure:
// it must be reported, and leave the older database whole.
test('a migration that fails is reported and changes nothing', async () => {
  const run = fresh()
  await run(THIRD_SCHEMA)
  await run('CREATE TABLE compatibility (in_the_way TEXT);')
  await assert.rejects(open(run), /already exists/)
  assert.equal(await versionOf(run), 3)
  assert.equal((await run("SELECT id FROM items WHERE kind = 'bead';")).length, 3)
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
  await assert.rejects(open(run), /the database has schema 9; this plugin reads 8/)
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

// Until every session is restarted, one of version 2.5 or older writes here
// through the `sqlite3` shell and the SQLite in it, another build than ours.
test('an older plugin and this one write one ledger at once', { skip: spawnSync('sqlite3', ['--version']).status !== 0 && 'there is no sqlite3' }, async () => {
  const db = join(freshFolder(), 'ledger.db')
  const older: Runner = async sql => {
    const ran = await execute(['sqlite3', '-bail', '-json', db], undefined, `.timeout 5000\nPRAGMA foreign_keys = ON;\n${sql}`)
    if (ran.exitCode !== 0) throw new LedgerDbError(ran.stderr)
    return ran.stdout.trim() === '' ? [] : JSON.parse(ran.stdout)
  }
  const newer = runnerOf(db)
  await open(older)
  await ensureProject(newer, ROOT, null, NOW)
  const session = await link(older)
  await Promise.all(
    Array.from({ length: 40 }, (_, i) =>
      openDecision(i % 2 === 0 ? older : newer, decision(session, { title: `D${i}`, sessionId: `s${i}` }), 'agent', NOW),
    ),
  )
  for (const run of [older, newer]) assert.equal((await itemsOf(run)).length, 40)
})
