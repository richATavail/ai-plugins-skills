/**
 * What the integration tests share: a runner over the ledger's own program with a
 * fresh database in a temporary directory for each test, and the project,
 * times and rows the tests are written in. Each `*.integration.ts` file is a
 * process of its own under `node --test`, so the files run side by side.
 * The folder is outside the plugin's tsconfig, whose types are the hooks
 * runtime's, not Node's.
 */
import { execFile } from 'node:child_process'
import { existsSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { after } from 'node:test'
import { fileURLToPath } from 'node:url'

import { programOf } from '../hooks/program.ts'
import { ensureProject, linkSession, load, open, runnerOn } from '../hooks/store.ts'
import type { NewDecision, NewTicket, Runner } from '../hooks/store.ts'
import type { CommandResult, CommandRunner } from '../types'

const dirs: string[] = []
after(() => dirs.forEach(dir => rmSync(dir, { recursive: true, force: true })))

/** Runs a real command, given `stdin`, as the host does for the plugin. */
export const execute = (argv: readonly string[], cwd: string | undefined, stdin: string): Promise<CommandResult> =>
  new Promise((resolve, reject) => {
    const child = execFile(argv[0] ?? '', argv.slice(1), { cwd }, (error, stdout, stderr) => {
      if (error !== null && typeof error.code !== 'number') reject(error)
      else resolve({ exitCode: error === null ? 0 : Number(error.code), stdout, stderr })
    })
    // One that ends without reading it is judged by how it ended.
    child.stdin?.on('error', () => undefined)
    child.stdin?.end(stdin)
  })

/** Runs a real command, as the plugin's runner does. */
export const command: CommandRunner = (argv, cwd) => execute(argv, cwd, '')

/** The build of the ledger's program under test: the one named, else the one `cargo build` leaves. */
const BUILD =
  process.env.LEDGER_PANE_PROGRAM ??
  fileURLToPath(new URL(`../../../../ledger-pane/target/debug/ledger-pane${process.platform === 'win32' ? '.exe' : ''}`, import.meta.url))
if (!existsSync(BUILD)) throw new Error(`There is no ${BUILD}: run \`cargo build\` in ledger-pane/ first.`)

/** The ledger's program, run as the plugin runs it. */
export const program = programOf((job, input) => execute([BUILD, 'plugin', job], undefined, input))

/** A runner over the database at `db`, as the plugin's is over the real one. */
export const runnerOf = (db: string): Runner => runnerOn(program, db)

/** A new folder, removed when the tests end. */
export function freshFolder(): string {
  const dir = mkdtempSync(join(tmpdir(), 'ledger-store-'))
  dirs.push(dir)

  return dir
}

/** A runner over a new database. */
export const fresh = (): Runner => runnerOf(join(freshFolder(), 'ledger.db'))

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
  linkSession(run, { project: ROOT, claudeSession, name: 'Oct 22', topic, topicAskedAt: null }, NOW)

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
