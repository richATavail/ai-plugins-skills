import { expect, test } from 'claude-code/testing'

import { programOf } from './program.ts'

const why = (words: string): Promise<string> =>
  programOf(() => Promise.reject(new Error(words)))('tool', {}).then(() => 'it worked', (error: unknown) => (error as Error).message)

// An update took the folder of an open chat's version away, and every call
// failed with nothing said of how it is mended.
test('a program that is gone says what brings it back', async () => {
  expect(await why("failed to start: ENOENT: no such file or directory, posix_spawn '/x/foreman'")).toContain('Typing /reload-plugins in this chat')
  expect(await why('EACCES')).toBe("foreman's program could not be run: Error: EACCES")
})
