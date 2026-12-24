/**
 * The lines `/ledger-terminal` shows, run as a person would: by the system's
 * own shell, after the real program copied itself to a home folder with a
 * space in its name. Run with `node --test integration/terminal.integration.ts`.
 */
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { join } from 'node:path'
import { test } from 'node:test'

import { COPY_FOLDER, terminalWords } from '../hooks/terminal.ts'
import { freshFolder, program } from './harness.ts'

const ON_WINDOWS = process.platform === 'win32'

/** What a shell prints for some lines, where `home` is the person's home folder. */
const shell = (home: string, lines: readonly string[]): string => {
  const [file, args] = ON_WINDOWS
    ? ['powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', lines.join('\n')]]
    : ['bash', ['--norc', '-O', 'expand_aliases', '-c', lines.join('\n')]]

  return execFileSync(file, args, { encoding: 'utf8', env: { ...process.env, HOME: home, USERPROFILE: home } }).trim()
}

test('the lines shown start the copy', async () => {
  const home = join(freshFolder(), 'Pat Doe')
  const folder = join(home, '.claude', 'ledger-pane', COPY_FOLDER)
  assert.equal(await program('install', { folder, is_update: true }), null)
  const copy = (await program('install', { folder, is_update: false })) as { version: string }

  // The lines to be typed are the ones set in.
  const [start = '', name = ''] = terminalWords(ON_WINDOWS, copy.version)
    .split('\n')
    .filter(line => line.startsWith('    '))
  assert.match(start, / view$/)
  const said = `ledger-pane ${copy.version}`
  assert.equal(shell(home, [start.replace(/ view$/, ' --version')]), said)
  assert.equal(shell(home, [name, 'ledger --version']), said)
})
