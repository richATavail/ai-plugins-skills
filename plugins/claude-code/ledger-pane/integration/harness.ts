/**
 * What the integration tests share: a runner over a real `sqlite3` with a
 * fresh database in a temporary directory for each test, and the project,
 * times and rows the tests are written in. Each `*.integration.ts` file is a
 * process of its own under `node --test`, so the files run side by side.
 * The folder is outside the plugin's tsconfig, whose types are the hooks
 * runtime's, not Node's.
 */
import { execFile } from 'node:child_process'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { after } from 'node:test'

import { LedgerDbError, PRELUDE, ensureProject, linkSession, load, open } from '../hooks/store.ts'
import type { NewDecision, NewTicket, Runner } from '../hooks/store.ts'

const dirs: string[] = []
after(() => dirs.forEach(dir => rmSync(dir, { recursive: true, force: true })))

/** A runner over a new database, as the plugin's runner is over the real one. */
export function fresh(): Runner {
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

export const NOW = '2026-10-22T12:00:00.000Z'
export const LATER = '2026-10-23T12:00:00.000Z'
export const ROOT = '/work/project'

/** A database opened and holding the one project the tests use. */
export async function ready(): Promise<Runner> {
  const run = fresh()
  await open(run)
  await ensureProject(run, ROOT, null, NOW)
  return run
}

/** Links a Claude Code session to a new ledger session in Unsorted and returns that ledger session's ID. */
export const link = (run: Runner, claudeSession = 's1', topic: string | null = null): Promise<string> =>
  linkSession(run, { project: ROOT, claudeSession, name: 'Oct 22', topic }, NOW)

/** Every item of the project the tests use. */
export const itemsOf = async (run: Runner) => (await load(run)).items.filter(item => item.project === ROOT)

/** A decision in the ledger session `ledgerSession`, with every field filled in. */
export const decision = (ledgerSession: string, overrides: Partial<NewDecision> = {}): NewDecision => ({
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

/** An open bead just captured from `bd`, which is its tracker unless a test says otherwise. */
export const ticket = (id: string, title: string, overrides: Partial<NewTicket> = {}): NewTicket => ({
  tracker: 'bd',
  id,
  title,
  status: 'open',
  isOpen: true,
  isChecked: true,
  url: null,
  source: 'shell',
  ...overrides,
})
