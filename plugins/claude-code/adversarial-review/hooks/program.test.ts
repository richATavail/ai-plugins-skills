import { describe, expect, test } from 'claude-code/testing'

import type { CommandResult } from '../types'
import { buildFor, homeFrom, programOf } from './program.ts'

const ran = (over: Partial<CommandResult> = {}): CommandResult => ({ exitCode: 0, stdout: '[]\n', stderr: '', isStdoutTruncated: false, ...over })

describe('the program', () => {
  // The words are uname's, but Windows' own, and ARM has two names.
  test('the build is the one for the system and the processor', () => {
    for (const [sysname, machine, build] of [
      ['Darwin', 'arm64', 'programs/macos-arm64/adversarial-review'],
      ['Darwin', 'x86_64', 'programs/macos-x86_64/adversarial-review'],
      ['Linux', 'aarch64', 'programs/linux-arm64/adversarial-review'],
      ['Linux', 'x86_64', 'programs/linux-x86_64/adversarial-review'],
      ['Windows_NT', 'arm64', 'programs/windows-arm64/adversarial-review.exe'],
      ['Windows_NT', 'x86_64', 'programs/windows-x86_64/adversarial-review.exe'],
      ['FreeBSD', 'x86_64', null],
      ['Linux', 'riscv64', null],
      ['constructor', 'arm64', null],
    ] as const) {
      expect(buildFor({ sysname, machine })).toBe(build)
    }
  })

  // The program looks in the same place for the person's settings, whatever a
  // Unix shell on Windows makes of HOME.
  test('the home folder on Windows is its own, not a Unix shell’s', () => {
    const [HOME, USERPROFILE] = ['/home/pat', 'C:\\Users\\pat']
    expect(homeFrom(true, { HOME, USERPROFILE })).toBe('C:/Users/pat')
    expect(homeFrom(true, { HOME: 'c:\\pat', USERPROFILE: '' })).toBe('C:/pat')
    expect(homeFrom(false, { HOME, USERPROFILE })).toBe('/home/pat')
    expect(homeFrom(false, { USERPROFILE })).toBeUndefined()
    expect(homeFrom(true, {})).toBeUndefined()
  })

  test('a job is given as JSON, and gives what it says', async () => {
    const asked: unknown[] = []
    const program = programOf(async (job, input) => {
      asked.push([job, input])
      return ran({ stdout: '{"name":"é"}\n' })
    })
    expect(await program(['tool', 'run'], { action: 'list' })).toEqual({ name: 'é' })
    expect(asked).toEqual([[['tool', 'run'], '{"action":"list"}']])
  })

  // An agent acts on the reason, so it must be the program's and not a guess.
  test('a job that gives nothing says why', async () => {
    for (const [answer, why] of [
      [async () => ran({ exitCode: 1, stdout: '', stderr: "field 'line' must be an integer\n" }), /^field 'line' must be an integer$/],
      [async () => ran({ exitCode: 134, stdout: '' }), /^the review’s program exited 134$/],
      [async () => ran({ stdout: '[{"a":', isStdoutTruncated: true }), /^the answer of the review’s program was too long$/],
      [async () => ran({ stdout: 'Hello' }), /^the review’s program gave no answer it could be read as$/],
      [() => Promise.reject(new Error("failed to start: ENOENT: no such file or directory, posix_spawn '/x'")), /^the review’s program is no longer where .* \/reload-plugins in this chat/],
      [() => Promise.reject(new Error('EACCES')), /^could not run the review’s program: Error: EACCES$/],
      [() => Promise.reject(new Error('aborted: still running after 15000ms')), /^the review’s program took longer than 15 seconds$/],
    ] as const) {
      const failed = await programOf(answer)(['tool', 'note'], {}).then(() => 'it worked', (error: unknown) => (error as Error).message)
      expect(failed).toMatch(why)
    }
  })
})
