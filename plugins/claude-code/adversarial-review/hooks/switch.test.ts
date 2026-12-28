import { expect, test } from 'claude-code/testing'

import { OFF_WORDS, switchIn, switchedWords } from './switch.ts'

test('only on and off by themselves are for the switch', () => {
  expect(switchIn(' off ')).toBe('off')
  expect(switchIn('ON')).toBe('on')
  for (const other of ['', 'turn off', 'offline', 'online']) expect(switchIn(other)).toBe(null)
})

test('it says from when on it holds, and how to go back', () => {
  for (const words of [switchedWords('off', false), switchedWords('on', true)]) expect(words).toContain('/reload-plugins')
  expect(switchedWords('off', false)).toContain('/review-pane on')
  expect(switchedWords('off', true)).toBe(OFF_WORDS)
  // Turned off and on again without a reload between.
  expect(switchedWords('on', false)).toBe('The reviews are on.')
})
