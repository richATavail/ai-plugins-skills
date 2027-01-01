import { expect, test } from 'claude-code/testing'

import { TooOld, programOf } from './program.ts'

const why = (words: string): Promise<string> =>
  programOf(() => Promise.reject(new Error(words)))('tool', {}).then(() => 'it worked', (error: unknown) => (error as Error).message)

// An update took the folder of an open chat's version away, and every call
// failed with nothing said of how it is mended.
test('a program that is gone says what brings it back', async () => {
  expect(await why("failed to start: ENOENT: no such file or directory, posix_spawn '/x/foreman'")).toContain('Typing /reload-plugins in this chat')
  expect(await why('EACCES')).toBe("foreman's program could not be run: Error: EACCES")
})

// The program gives this one refusal an exit code of its own. Any other failure
// that were taken for it would have the person type what mends nothing.
test('only its own exit code says that the program is too old for the record', async () => {
  const failed = (exitCode: number, stderr: string): Promise<unknown> =>
    programOf(() => Promise.resolve({ exitCode, stdout: '', stderr }))('tick', {}).then(() => null, (error: unknown) => error)
  const old = await failed(3, 'foreman: whatever it says\n')
  expect(old instanceof TooOld).toBe(true)
  expect((old as Error).message).toContain('until you type /reload-plugins')
  // It cannot be known whether the update is installed already.
  expect((old as Error).message).toContain('If that changes nothing, the update is not installed yet')
  for (const code of [1, 2, 101]) {
    const other = await failed(code, 'foreman: the record has schema 99\n')
    expect(other instanceof TooOld).toBe(false)
    expect((other as Error).message).toBe('the record has schema 99')
  }
})
