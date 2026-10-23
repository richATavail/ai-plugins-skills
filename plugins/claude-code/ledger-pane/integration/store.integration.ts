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
  changeDecision,
  ensureProject,
  load,
  open,
  openDecision,
  prune,
  refreshBeads,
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

const decision = (overrides: Partial<NewDecision> = {}): NewDecision => ({
  project: ROOT,
  title: 'Which store?',
  options: ['SQLite', 'JSON'],
  source: 'tool',
  sessionId: 's1',
  status: 'open',
  resolution: null,
  ...overrides,
})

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

// User text reaches SQL only inside a JSON literal; quotes, statement
// separators and control characters must come back byte for byte. A NUL,
// which sqlite3 would end the text at, comes back as U+FFFD with the rest
// of the text intact.
test('hostile text round-trips unchanged', async () => {
  const run = await ready()
  const title = `it's "quoted"; DROP TABLE items; -- \\ back\nslash\t✓ \\u0000 \u0000 end`
  await openDecision(run, decision({ title, options: ["a'b", 'c;d'] }), 'agent', NOW)
  const [item] = await load(run, ROOT)
  assert.equal(item?.title, title.replace('\u0000', '�'))
  assert.deepEqual(item?.kind === 'decision' ? item.options : null, ["a'b", 'c;d'])
})

// A decision's standing moves open → resolved → open, and settledAt follows
// it, since the pane groups by it.
test('a decision resolves and reopens', async () => {
  const run = await ready()
  const id = await openDecision(run, decision(), 'agent', NOW)
  assert.match(id, /^D-[0-9A-HJKMNP-TV-Z]{4}$/)
  assert.equal(await changeDecision(run, { project: ROOT, id }, { status: 'resolved', resolution: 'SQLite' }, 'person', 'resolved', 's1', LATER), true)
  let [item] = await load(run, ROOT)
  assert.equal(item?.status, 'resolved')
  assert.equal(item?.settledAt, LATER)
  await changeDecision(run, { project: ROOT, id }, { status: 'open', resolution: null }, 'person', 'reopened', 's1', LATER)
  ;[item] = await load(run, ROOT)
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

// Beads keep bd's status; a bead bd no longer finds becomes gone and stops
// being asked about.
test('beads are tracked once and refreshed from bd', async () => {
  const run = await ready()
  await trackBead(run, ROOT, { id: 'ws-a1', title: 'First', status: 'open' }, 's1', NOW)
  await trackBead(run, ROOT, { id: 'ws-a1', title: 'Duplicate', status: 'open' }, 's1', NOW)
  await trackBead(run, ROOT, { id: 'ws-b2.1', title: 'Child', status: 'open' }, 's1', NOW)
  await refreshBeads(run, ROOT, [{ id: 'ws-a1', title: 'First, renamed', status: 'closed' }], ['ws-b2.1'], LATER)
  const items = await load(run, ROOT)
  const first = items.find(item => item.id === 'ws-a1')
  assert.equal(items.length, 2)
  assert.equal(first?.title, 'First, renamed')
  assert.equal(first?.settledAt, LATER)
  assert.equal(items.find(item => item.id === 'ws-b2.1')?.status, 'gone')
  assert.deepEqual(await trackedBeads(run, ROOT), ['ws-a1'])
})

// Only the person's changes are told to Claude, only in the session they
// were made in, and each only once.
test('notes are the person’s, per session, delivered once', async () => {
  const run = await ready()
  const id = await openDecision(run, decision(), 'agent', NOW)
  await changeDecision(run, { project: ROOT, id }, { status: 'resolved', resolution: 'SQLite' }, 'person', 'resolved', 's1', NOW)
  await trackBead(run, ROOT, { id: 'ws-c3', title: 'Bead', status: 'open' }, 's1', NOW)
  await untrack(run, { project: ROOT, id: 'ws-c3' }, 'Bead', 's2', NOW)
  assert.deepEqual(await takeNotes(run, 's1'), [{ itemId: id, title: 'Which store?', action: 'resolved', detail: 'SQLite' }])
  assert.deepEqual(await takeNotes(run, 's1'), [])
  assert.deepEqual(await takeNotes(run, 's2'), [{ itemId: 'ws-c3', title: 'Bead', action: 'untracked', detail: null }])
  assert.equal((await load(run, ROOT)).length, 1)
})

// Pruning keeps every outstanding item, however old.
test('prune removes old settled items only', async () => {
  const run = await ready()
  const settled = await openDecision(run, decision({ status: 'resolved', resolution: 'x' }), 'agent', NOW)
  const outstanding = await openDecision(run, decision(), 'agent', NOW)
  await prune(run, LATER)
  assert.deepEqual((await load(run, ROOT)).map(item => item.id), [outstanding])
  assert.notEqual(settled, outstanding)
})

// Parallel sessions write the same file; WAL and the busy timeout must
// serialize them without losing a write.
test('concurrent writers all land', async () => {
  const run = await ready()
  const ids = await Promise.all(
    Array.from({ length: 20 }, (_, i) => openDecision(run, decision({ title: `D${i}`, sessionId: `s${i}` }), 'agent', NOW)),
  )
  assert.equal(new Set(ids).size, 20)
  assert.equal((await load(run, ROOT)).length, 20)
})
