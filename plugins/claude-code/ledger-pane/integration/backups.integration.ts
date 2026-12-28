/**
 * The copy made before an upgrade, against the ledger's own program and real files:
 * made and checked before anything changes, kept apart from any other, and
 * deleted when its time is up and never otherwise. Run with
 * `node --test integration/backups.integration.ts`.
 */
import assert from 'node:assert/strict'
import { copyFileSync, mkdirSync, readdirSync, rmSync, statSync, unlinkSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { test } from 'node:test'

import { type BackupTools, copyOfToday, deleteExpired, keepCopy, listCopies } from '../hooks/backups.ts'
import { SCHEMA_VERSION, ensureProject, ledgerFile, open, } from '../hooks/store.ts'
import type { Runner } from '../hooks/store.ts'
import { ROOT, freshFolder, program, runnerOf } from './harness.ts'
import { FIRST_SCHEMA, THIRD_SCHEMA } from './schemas.ts'

const TOOLS: BackupTools = {
  program,
  database: path => ledgerFile(runnerOf(path)),
  list: async folder =>
    readdirSync(folder, { withFileTypes: true }).map(one => ({ name: one.name, kind: one.isFile() ? 'file' : one.isDirectory() ? 'dir' : 'other' })),
  remove: async path => unlinkSync(path),
}

const schemaVersion = (run: Runner): Promise<number> => ledgerFile(run).version()

/** Deletes what has expired as a session's start does, from the copies then there. */
const expire = async (tools: BackupTools, folder: string, at: Date): Promise<void> =>
  deleteExpired(tools, folder, await listCopies(tools, folder), 20, at)

/** Noon on a day where the test runs, since a copy is named for the person's day. */
const day = (year: number, month: number, date: number): Date => new Date(year, month - 1, date, 12)
const DEC_21 = day(2026, 12, 21)
const LATER_YEAR = '2029-06-01T12:00:00.000Z'

/** A folder holding a ledger of an older version, and how to open it as a session starting on `at` does. */
async function older(schema: string) {
  const folder = freshFolder()
  const run = runnerOf(join(folder, 'ledger.db'))
  await run(schema)

  return { folder, run, start: (at = DEC_21, tools = TOOLS) => open(run, async version => void (await keepCopy(tools, folder, version, at))) }
}

/** The files in a folder but for the ledger's own. */
const besideLedger = (folder: string): string[] => readdirSync(folder).filter(name => !/^ledger\.db(-wal|-shm)?$/.test(name)).sort()

const titles = async (run: Runner): Promise<unknown[]> => (await run('SELECT title FROM items ORDER BY title;')).map(row => row.title)

// The one way back: every row, at the version the older plugin reads.
test('an upgrade leaves a sound copy of what was there, at its old version', async () => {
  for (const [schema, version] of [[FIRST_SCHEMA, 1], [THIRD_SCHEMA, 3]] as const) {
    const { folder, run, start } = await older(schema)
    const before = await titles(run)
    await start()
    assert.equal(await schemaVersion(run), SCHEMA_VERSION)
    assert.deepEqual(besideLedger(folder), [`ledger-v${version}-2026-12-21.db`])
    const copy = runnerOf(join(folder, `ledger-v${version}-2026-12-21.db`))
    assert.equal(await ledgerFile(copy).isSound(), true)
    assert.equal(await schemaVersion(copy), version)
    assert.deepEqual(await titles(copy), before)
  }
})

test('the second schema is copied too', async () => {
  const { folder, run, start } = await older(THIRD_SCHEMA)
  await run('ALTER TABLE sessions DROP COLUMN first_prompt; PRAGMA user_version = 2;')
  await start()
  assert.deepEqual(besideLedger(folder), ['ledger-v2-2026-12-21.db'])
})

// Nothing was there to go back to, or nothing is about to change.
test('a new ledger and one up to date are not copied', async () => {
  const { folder, start } = await older('')
  await start()
  await start()
  assert.deepEqual(besideLedger(folder), [])
})

// The person restarts several sessions at once after an update. The upgrade
// takes a step for each schema, and a session that finds the ledger between two
// copies it as it then is: it may be an older plugin's, which stops there.
test('sessions starting at once leave one copy of each schema between them', async () => {
  const { folder, run, start } = await older(THIRD_SCHEMA)
  await Promise.all([start(), start(), start(), start()])
  assert.equal(await schemaVersion(run), SCHEMA_VERSION)
  const [first, ...others] = besideLedger(folder)
  assert.equal(first, 'ledger-v3-2026-12-21.db')
  assert.deepEqual(others.filter(name => name !== 'ledger-v4-2026-12-21.db'), [])
  for (const [at, name] of [first, ...others].entries()) {
    const copy = runnerOf(join(folder, name))
    assert.deepEqual([await schemaVersion(copy), await ledgerFile(copy).isSound()], [3 + at, true])
  }
})

// What the sessions above meet only now and then.
test('a ledger found between two steps is copied as it is', async () => {
  const { folder, run, start } = await older(THIRD_SCHEMA)
  await open(run)
  await run('DROP TABLE question_words; DROP TABLE questions; DROP TABLE held_answers; DROP TABLE batch; DROP INDEX events_of; ALTER TABLE events DROP COLUMN is_from_pane; PRAGMA user_version = 4;')
  await start()
  assert.equal(await schemaVersion(run), SCHEMA_VERSION)
  assert.deepEqual(besideLedger(folder), ['ledger-v4-2026-12-21.db'])
})

// Someone who went back and upgrades again the same day has two different
// ledgers, and neither copy may cost them the other.
test('a second upgrade in a day keeps its own copy beside the first', async () => {
  const { folder, run, start } = await older(THIRD_SCHEMA)
  await start()
  for (const beside of ['-wal', '-shm']) rmSync(join(folder, `ledger.db${beside}`), { force: true })
  copyFileSync(join(folder, 'ledger-v3-2026-12-21.db'), join(folder, 'ledger.db'))
  await run("UPDATE items SET title = 'Changed since' WHERE id = 'ws-a1';")
  await start()
  assert.deepEqual(besideLedger(folder), ['ledger-v3-2026-12-21-2.db', 'ledger-v3-2026-12-21.db'])
  assert.ok((await titles(runnerOf(join(folder, 'ledger-v3-2026-12-21-2.db')))).includes('Changed since'))
  assert.ok((await titles(runnerOf(join(folder, 'ledger-v3-2026-12-21.db')))).includes('Open bead'))
})

// Without a copy there would be no way back, so nothing may change.
test('a ledger that cannot be copied is not upgraded, and says why', async () => {
  const { folder, run, start } = await older(THIRD_SCHEMA)
  const before = await titles(run)
  const lost: BackupTools = { ...TOOLS, program: (job, input) => program(job, { ...(input as object), database: `${folder}/no-such-folder/ledger.db` }) }
  await assert.rejects(start(DEC_21, lost), /the ledger was not upgraded, since it could not be copied first: unable to open/)
  assert.equal(await schemaVersion(run), 3)
  assert.deepEqual(await titles(run), before)
  assert.deepEqual(besideLedger(folder), [])
  // The next start, with the trouble gone, goes through.
  await start()
  assert.equal(await schemaVersion(run), SCHEMA_VERSION)
})

// Another session may upgrade while this one copies; that is no failure.
test('a copy overtaken by another session’s upgrade does not stop this one', async () => {
  const { folder, run, start } = await older(THIRD_SCHEMA)
  const overtaken = open(run, async version => {
    await start()
    await keepCopy(TOOLS, folder, version, DEC_21)
  })
  await overtaken
  assert.equal(await schemaVersion(run), SCHEMA_VERSION)
  assert.deepEqual(besideLedger(folder), ['ledger-v3-2026-12-21.db'])
})

// Kept through the last day it was promised for, gone the day after.
test('a copy is deleted once done items of its day are, and not before', async () => {
  const { folder, run, start } = await older(THIRD_SCHEMA)
  await start()
  writeFileSync(join(folder, 'ledger-v3-2026-12-21.db.abc123.part'), 'left by a session that was stopped')
  await expire(TOOLS, folder, day(2027, 1, 10))
  assert.equal(besideLedger(folder).length, 2)
  await expire(TOOLS, folder, day(2027, 1, 11))
  assert.deepEqual(besideLedger(folder), [])
})

// The folder is the person's too: only names this plugin gives are its own.
test('no other file is ever deleted', async () => {
  const { folder, run, start } = await older(THIRD_SCHEMA)
  await start()
  const theirs = ['ledger-1.0.0.db', 'ledger-v3-2026-12-21.db.bak', 'my ledger-v3-2026-12-21.db', 'ledger-v3.db', 'trackers.json']
  // Windows has no such names.
  if (process.platform !== 'win32') theirs.push('x\nledger-v3-2026-12-21.db.txt')
  for (const name of theirs) writeFileSync(join(folder, name), 'theirs')
  await expire(TOOLS, folder, day(2030, 1, 1))
  assert.deepEqual(besideLedger(folder), [...theirs].sort())
  assert.equal(await schemaVersion(run), SCHEMA_VERSION)
})

// A damaged ledger is when the copy is needed most.
test('an expired copy outlives a ledger that is not sound', async () => {
  const { folder, start } = await older(THIRD_SCHEMA)
  await start()
  const answer = async () => [{ integrity_check: 'row 3 missing from index events_waiting' }]
  const damaged: BackupTools = { ...TOOLS, database: () => ({ ...ledgerFile(answer), oldestRecord: async () => '2026-01-01T00:00:00.000Z' }) }
  await assert.rejects(expire(damaged, folder, day(2030, 1, 1)), /not sound/)
  assert.equal(besideLedger(folder).length, 1)
})

// One that is stuck must not keep the others from going.
test('a copy that cannot be deleted is reported, and the rest go', async () => {
  const { folder, start } = await older(THIRD_SCHEMA)
  await start()
  const [stuck, other] = ['ledger-v3-2026-12-21.db', 'ledger-v3-2026-12-21-2.db']
  writeFileSync(join(folder, other), '')
  const tools: BackupTools = { ...TOOLS, remove: path => (path.endsWith(stuck) ? Promise.reject(new Error('not permitted')) : TOOLS.remove(path)) }
  await assert.rejects(expire(tools, folder, day(2030, 1, 1)), /not permitted/)
  assert.deepEqual(besideLedger(folder), [stuck])
})

// Sessions that start together find the same copies due to go.
test('a copy another session deleted first is no failure', async () => {
  const { folder, start } = await older(THIRD_SCHEMA)
  await start()
  const late: BackupTools = {
    ...TOOLS,
    remove: async path => {
      await TOOLS.remove(path)
      await TOOLS.remove(path)
    },
  }
  await expire(late, folder, day(2030, 1, 1))
  assert.deepEqual(besideLedger(folder), [])
})

// What is in it is not the plugin's, whatever it is called.
test('a folder named as a copy is not taken for one', async () => {
  const { folder, start } = await older(THIRD_SCHEMA)
  await start()
  mkdirSync(join(folder, 'ledger-v3-2026-12-20.db'))
  assert.deepEqual((await listCopies(TOOLS, folder)).map(copy => copy.name), ['ledger-v3-2026-12-21.db'])
  await expire(TOOLS, folder, day(2030, 1, 1))
  assert.deepEqual(besideLedger(folder), ['ledger-v3-2026-12-20.db'])
})

// A folder's name is the person's, and reaches SQL as a value, not as text.
test('a home folder with a quote and a space in its name works', async () => {
  const folder = join(freshFolder(), "pat's home")
  mkdirSync(folder)
  const run = runnerOf(join(folder, 'ledger.db'))
  await run(THIRD_SCHEMA)
  await open(run, async version => void (await keepCopy(TOOLS, folder, version, DEC_21)))
  assert.deepEqual((await listCopies(TOOLS, folder)).map(copy => copy.name), ['ledger-v3-2026-12-21.db'])
})

// A new ledger is sound, and knows nothing of what the old one held: the
// copies of the one that was lost are then all there is.
test('a ledger that replaced a lost one deletes none of its copies', async () => {
  const { folder, start } = await older(THIRD_SCHEMA)
  await start()
  for (const name of readdirSync(folder)) if (name.startsWith('ledger.db')) rmSync(join(folder, name))
  const replacement = runnerOf(join(folder, 'ledger.db'))
  await open(replacement)
  await assert.rejects(expire(TOOLS, folder, day(2030, 1, 1)), /nothing from before/)
  await ensureProject(replacement, ROOT, null, LATER_YEAR)
  // Said, so that a copy that outstays its date can be explained.
  await assert.rejects(expire(TOOLS, folder, day(2030, 1, 1)), /nothing from before/)
  assert.deepEqual(besideLedger(folder), ['ledger-v3-2026-12-21.db'])
})

// The person follows the pane to a file, so it must be the last one made.
test('the newest of a day’s copies is the one named', async () => {
  const folder = freshFolder()
  for (const name of ['-2', '-10', '', '-9'].map(nth => `ledger-v3-2026-12-21${nth}.db`)) writeFileSync(join(folder, name), '')
  writeFileSync(join(folder, 'ledger-v3-2026-12-21-11.db.abc.part'), '')
  assert.equal(copyOfToday(await listCopies(TOOLS, folder), 20, DEC_21)?.name, 'ledger-v3-2026-12-21-10.db')
})

test('a folder, or a file of the person’s, in the copy’s place is left alone', async () => {
  const { folder, start } = await older(THIRD_SCHEMA)
  mkdirSync(join(folder, 'ledger-v3-2026-12-21.db'))
  writeFileSync(join(folder, 'ledger-v3-2026-12-21-2.db'), 'theirs')
  await start()
  assert.deepEqual(readdirSync(join(folder, 'ledger-v3-2026-12-21.db')), [])
  assert.equal(statSync(join(folder, 'ledger-v3-2026-12-21-2.db')).size, 6)
  assert.equal(await schemaVersion(runnerOf(join(folder, 'ledger-v3-2026-12-21-3.db'))), 3)
})

// An older plugin may take the ledger part of the way while this one copies.
test('a ledger upgraded part of the way meanwhile is copied again', async () => {
  const { folder, run } = await older(THIRD_SCHEMA)
  await run('ALTER TABLE sessions DROP COLUMN first_prompt; PRAGMA user_version = 2;')
  let isFirst = true
  await open(run, async version => {
    if (isFirst) await run("ALTER TABLE sessions ADD COLUMN first_prompt TEXT; PRAGMA user_version = 3;")
    isFirst = false
    await keepCopy(TOOLS, folder, version, DEC_21)
  })
  assert.equal(await schemaVersion(run), SCHEMA_VERSION)
  assert.deepEqual(besideLedger(folder), ['ledger-v3-2026-12-21.db'])
})
