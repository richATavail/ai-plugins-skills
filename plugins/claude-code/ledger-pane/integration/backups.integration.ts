/**
 * The copy made before an upgrade, against a real `sqlite3` and real files:
 * made and checked before anything changes, kept apart from any other, and
 * deleted when its time is up and never otherwise. Run with
 * `node --test integration/backups.integration.ts`.
 */
import assert from 'node:assert/strict'
import { mkdirSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { test } from 'node:test'

import { type BackupTools, copyOfToday, deleteExpired, keepCopy, listCopies } from '../hooks/backups.ts'
import { SCHEMA_VERSION, ensureProject, ledgerFile, open, rows } from '../hooks/store.ts'
import type { Runner } from '../hooks/store.ts'
import { ROOT, command, freshFolder, runnerOf } from './harness.ts'
import { FIRST_SCHEMA, THIRD_SCHEMA } from './schemas.ts'

const TOOLS: BackupTools = { run: command, database: path => ledgerFile(runnerOf(path)) }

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

const titles = async (run: Runner): Promise<unknown[]> => rows(await run('SELECT title FROM items ORDER BY title;')).map(row => row.title)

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

// The person restarts several sessions at once after an update.
test('sessions starting at once leave one copy between them', async () => {
  const { folder, run, start } = await older(THIRD_SCHEMA)
  await Promise.all([start(), start(), start(), start()])
  assert.equal(await schemaVersion(run), SCHEMA_VERSION)
  assert.deepEqual(besideLedger(folder), ['ledger-v3-2026-12-21.db'])
  assert.equal(await schemaVersion(runnerOf(join(folder, 'ledger-v3-2026-12-21.db'))), 3)
})

// Someone who went back and upgrades again the same day has two different
// ledgers, and neither copy may cost them the other.
test('a second upgrade in a day keeps its own copy beside the first', async () => {
  const { folder, run, start } = await older(THIRD_SCHEMA)
  await start()
  await run(`.restore '${join(folder, 'ledger-v3-2026-12-21.db')}'`)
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
  const lost: BackupTools = { ...TOOLS, database: path => ({ ...TOOLS.database(path), copyTo: to => TOOLS.database(path).copyTo(`${folder}/no-such-folder/${to}`) }) }
  await assert.rejects(start(DEC_21, lost), /the ledger was not upgraded, since it could not be copied first: /)
  assert.equal(await schemaVersion(run), 3)
  assert.deepEqual(await titles(run), before)
  assert.deepEqual(besideLedger(folder), [])
  // The next start, with the trouble gone, goes through.
  await start()
  assert.equal(await schemaVersion(run), SCHEMA_VERSION)
})

test('a copy that is damaged or of another version is thrown away', async () => {
  for (const [name, spoil] of [
    ['damaged', async (path: string) => writeFileSync(path, 'not a database, but long enough to be read as the start of one'.repeat(20))],
    ['another version', async (path: string) => void (await runnerOf(path)('PRAGMA user_version = 4;'))],
  ] as const) {
    const { folder, run, start } = await older(THIRD_SCHEMA)
    const spoiling: BackupTools = {
      ...TOOLS,
      database: path => ({
        ...TOOLS.database(path),
        copyTo: async to => {
          await TOOLS.database(path).copyTo(to)
          await spoil(to)
        },
      }),
    }
    await assert.rejects(start(DEC_21, spoiling), /not upgraded/, name)
    assert.equal(await schemaVersion(run), 3, name)
    assert.deepEqual(besideLedger(folder), [], name)
  }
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
  const theirs = ['ledger-1.0.0.db', 'ledger-v3-2026-12-21.db.bak', 'my ledger-v3-2026-12-21.db', 'ledger-v3.db', 'trackers.json', 'x\nledger-v3-2026-12-21.db.txt']
  for (const name of theirs) writeFileSync(join(folder, name), 'theirs')
  await expire(TOOLS, folder, day(2030, 1, 1))
  assert.deepEqual(besideLedger(folder), [...theirs].sort())
  assert.equal(await schemaVersion(run), SCHEMA_VERSION)
})

// A damaged ledger is when the copy is needed most.
test('an expired copy outlives a ledger that is not sound', async () => {
  const { folder, start } = await older(THIRD_SCHEMA)
  await start()
  const answer = async () => '[{"integrity_check":"row 3 missing from index events_waiting"}]'
  const damaged: BackupTools = { ...TOOLS, database: () => ({ ...ledgerFile(answer), oldestRecord: async () => '2026-01-01T00:00:00.000Z' }) }
  await assert.rejects(expire(damaged, folder, day(2030, 1, 1)), /not sound/)
  assert.equal(besideLedger(folder).length, 1)
})

test('a copy that cannot be deleted is reported', async () => {
  const { folder, run, start } = await older(THIRD_SCHEMA)
  await start()
  const stuck: BackupTools = { ...TOOLS, run: async (argv, cwd) => (argv[0] === 'rm' ? { exitCode: 1, stdout: '', stderr: 'rm: not permitted\n' } : command(argv, cwd)) }
  await assert.rejects(expire(stuck, folder, day(2030, 1, 1)), /rm: not permitted/)
})

// A folder's name is the person's, and reaches SQL as a value, not as text.
test('a home folder with a quote and a space in its name works', async () => {
  const folder = join(freshFolder(), "pat's home")
  await command(['mkdir', folder], '/')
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

// Success is a copy that is there and good, not a command that said so.
test('a copy lost while it is named is a failure, not a success', async () => {
  const { folder, run, start } = await older(THIRD_SCHEMA)
  const losing: BackupTools = {
    ...TOOLS,
    run: async (argv, cwd) => {
      if (argv[0] !== 'mv') return command(argv, cwd)
      rmSync(argv[2] ?? '')
      return { exitCode: 1, stdout: '', stderr: 'mv: input/output error\n' }
    },
  }
  await assert.rejects(start(DEC_21, losing), /not upgraded.*input\/output error/)
  assert.equal(await schemaVersion(run), 3)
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

// Listing cut short may leave out the very name that is taken.
test('a listing that was cut short is not relied on', async () => {
  const { folder, run, start } = await older(THIRD_SCHEMA)
  const short: BackupTools = { ...TOOLS, run: async (argv, cwd) => ({ ...(await command(argv, cwd)), isStdoutTruncated: argv[0] === 'ls' }) }
  await assert.rejects(start(DEC_21, short), /not upgraded/)
  assert.equal(await schemaVersion(run), 3)
})

// Some systems have no cmp; one copy too many is better than no ledger.
test('without a way to compare, a second copy is kept', async () => {
  const { folder, start } = await older(THIRD_SCHEMA)
  const plain: BackupTools = { ...TOOLS, run: async (argv, cwd) => (argv[0] === 'cmp' ? Promise.reject(new Error('cmp: not found')) : command(argv, cwd)) }
  await keepCopy(plain, folder, 3, DEC_21)
  await start(DEC_21, plain)
  assert.deepEqual(besideLedger(folder), ['ledger-v3-2026-12-21-2.db', 'ledger-v3-2026-12-21.db'])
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

// It holds what the ledger does, so no one else may read it either.
test('a copy is the person’s alone to read', async () => {
  const { folder, start } = await older(THIRD_SCHEMA)
  await start()
  assert.equal(statSync(join(folder, 'ledger-v3-2026-12-21.db')).mode & 0o777, 0o600)
})

// Another session may take the name after this one saw it free.
test('a name taken at the last moment is not replaced', async () => {
  const { folder, start } = await older(THIRD_SCHEMA)
  const taken = join(folder, 'ledger-v3-2026-12-21.db')
  let isTaken = false
  const racing: BackupTools = {
    ...TOOLS,
    run: async (argv, cwd) => {
      if (argv[0] === 'mv' && !isTaken) {
        writeFileSync(taken, 'theirs')
        isTaken = true
      }
      return command(argv, cwd)
    },
  }
  await start(DEC_21, racing)
  assert.equal(statSync(taken).size, 6)
  assert.equal(await schemaVersion(runnerOf(join(folder, 'ledger-v3-2026-12-21-2.db'))), 3)
})

// Some network and memory-card disks refuse it, and a stricter mode is not
// worth going without a ledger for.
test('a disk that will not change who may read a file does not stop the upgrade', async () => {
  const { folder, run, start } = await older(THIRD_SCHEMA)
  const fixed: BackupTools = { ...TOOLS, run: async (argv, cwd) => (argv[0] === 'chmod' ? { exitCode: 1, stdout: '', stderr: 'chmod: not supported' } : command(argv, cwd)) }
  await start(DEC_21, fixed)
  assert.equal(await schemaVersion(run), SCHEMA_VERSION)
  assert.deepEqual(besideLedger(folder), ['ledger-v3-2026-12-21.db'])
})
