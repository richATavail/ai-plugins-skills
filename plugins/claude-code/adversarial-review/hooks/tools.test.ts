import { expect, test } from 'claude-code/testing'

import { givenBy } from './tools.ts'

// A misspelled argument that went missing here would never be told of.
test('the program is given all that the call says, and where the session is', () => {
  const call = { tool: 'x', tool_use_id: 't1', agentId: 'a1', consent: 'yes', run: 'r', finding: { id: 'F1' }, resoluton: 'typo' }
  expect(givenBy(call, '/work')).toEqual({ cwd: '/work', run: 'r', finding: { id: 'F1' }, resoluton: 'typo' })
  expect(givenBy({ cwd: '/other', run: 'r' }, '/work')).toEqual({ cwd: '/other', run: 'r' })
})
