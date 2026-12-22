import { describe, expect, test } from 'claude-code/testing'

import { runFailure } from './commands.ts'

describe('why a command gave no answer', () => {
  // The host's own words for a slow command, taken from a live pane, read
  // as though the program were missing.
  test('a command stopped at its time limit was slow, not missing', () => {
    const stopped = new Error('ledger-pane: $.process.run(bd) aborted: still running after 15000ms')
    expect(runFailure('bd', stopped)).toBe('bd took longer than 15 seconds')
  })

  // What is not known is passed on whole, or its reason would be lost.
  test('any other error is given as it is', () => {
    expect(runFailure('bd', new Error('bd: not found'))).toBe('could not run bd: Error: bd: not found')
    expect(runFailure('trk', 'aborted')).toBe('could not run trk: aborted')
  })
})
