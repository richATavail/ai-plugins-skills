import { describe, expect, test } from 'claude-code/testing'

import type { CommandResult } from '../types'
import { buildFor, homeFrom, programOf } from './program.ts'

const ran = (over: Partial<CommandResult> = {}): CommandResult => ({ exitCode: 0, stdout: '[]\n', stderr: '', isStdoutTruncated: false, ...over })

describe('the program', () => {
  // The words are uname's, but Windows' own, and ARM has two names.
  test('the build is the one for the system and the processor', () => {
    for (const [sysname, machine, build] of [
      ['Darwin', 'arm64', 'programs/macos-arm64/ledger-pane'],
      ['Darwin', 'x86_64', 'programs/macos-x86_64/ledger-pane'],
      ['Linux', 'aarch64', 'programs/linux-arm64/ledger-pane'],
      ['Linux', 'x86_64', 'programs/linux-x86_64/ledger-pane'],
      ['Windows_NT', 'arm64', 'programs/windows-arm64/ledger-pane.exe'],
      ['Windows_NT', 'x86_64', 'programs/windows-x86_64/ledger-pane.exe'],
      ['FreeBSD', 'x86_64', null],
      ['Linux', 'riscv64', null],
      ['constructor', 'arm64', null],
    ] as const) {
      expect(buildFor({ sysname, machine })).toBe(build)
    }
  })

  // The ledger's program looks in the same place, whatever a Unix shell on
  // Windows makes of HOME; with two, the pane and the view would differ.
  test('the home folder on Windows is its own, not a Unix shell’s', () => {
    const [HOME, USERPROFILE] = ['/home/pat', 'C:\\Users\\pat']
    expect(homeFrom(true, { HOME, USERPROFILE })).toBe('C:/Users/pat')
    expect(homeFrom(true, { HOME: 'c:\\pat', USERPROFILE: '' })).toBe('C:/pat')
    expect(homeFrom(false, { HOME, USERPROFILE })).toBe('/home/pat')
    expect(homeFrom(false, { USERPROFILE })).toBeUndefined()
    expect(homeFrom(true, {})).toBeUndefined()
  })

  test('a job is given as JSON, and gives what it says', async () => {
    const asked: string[][] = []
    const program = programOf(async (job, input) => {
      asked.push([job, input])
      return ran({ stdout: '{"name":"é"}\n' })
    })
    expect(await program('copy', { day: '2026-12-21' })).toEqual({ name: 'é' })
    expect(asked).toEqual([['copy', '{"day":"2026-12-21"}']])
  })

  // The pane shows the reason, so it must be the program's and not a guess.
  test('a job that gives nothing says why', async () => {
    for (const [answer, why] of [
      [async () => ran({ exitCode: 1, stdout: '', stderr: 'UNIQUE constraint failed: t.x\n' }), /^UNIQUE constraint failed: t\.x$/],
      [async () => ran({ exitCode: 134, stdout: '' }), /^the ledger’s program exited 134$/],
      [async () => ran({ stdout: '[{"a":', isStdoutTruncated: true }), /^the answer of the ledger’s program was too long$/],
      [async () => ran({ stdout: 'Hello' }), /^the ledger’s program gave no answer it could be read as$/],
      [() => Promise.reject(new Error("failed to start: ENOENT: no such file or directory, posix_spawn '/x'")), /^the ledger’s program is no longer where .* \/reload-plugins in this chat/],
      [() => Promise.reject(new Error('EACCES')), /^could not run the ledger’s program: Error: EACCES$/],
      [() => Promise.reject(new Error('aborted: still running after 15000ms')), /^the ledger’s program took longer than 15 seconds$/],
    ] as const) {
      const failed = await programOf(answer)('sql', {}).then(() => 'it worked', (error: unknown) => (error as Error).message)
      expect(failed).toMatch(why)
    }
  })
})
