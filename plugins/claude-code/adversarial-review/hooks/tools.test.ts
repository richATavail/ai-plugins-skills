import { expect, test } from 'claude-code/testing'

import { givenBy } from './tools.ts'

// A misspelled argument that went missing here would never be told of.
test('the program is given all that the call says, and where the session is', () => {
  const call = { tool: 'x', tool_use_id: 't1', agentId: 'a1', consent: 'yes', run: 'r', finding: { id: 'F1' }, resoluton: 'typo' }
  expect(givenBy(call, '/work')).toEqual({ cwd: '/work', run: 'r', finding: { id: 'F1' }, resoluton: 'typo' })
  expect(givenBy({ cwd: '/other', run: 'r' }, '/work')).toEqual({ cwd: '/other', run: 'r' })
})

// The program starts in a folder of the plugin's own, so a relative one would
// be looked for there.
test('a relative folder goes by where the session is', () => {
  const given = (cwd: string, root: string) => givenBy({ cwd }, root).cwd
  expect([given('sub', '/work'), given('../lib', '/work/app'), given('sub', '/')]).toEqual(['/work/sub', '/work/app/../lib', '/sub'])
  expect(given('sub', 'C:\\work')).toBe('C:\\work/sub')
  for (const whole of ['/other', 'C:\\other', 'c:/other', '\\\\server\\share']) expect(given(whole, 'C:\\work')).toBe(whole)
  // The program says what is wrong with one that is no text.
  expect(givenBy({ cwd: 3 }, '/work').cwd).toBe(3)
})
