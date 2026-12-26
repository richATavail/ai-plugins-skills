import { expect, test } from 'claude-code/testing'

import { isRunFolder, partOf } from './costs.ts'

const RUN = '/work/a project/.adversarial-review/20260101T000000Z-aaa'

test('an agent of a review is known by what it is told', () => {
  expect(partOf(`Read \`${RUN}/brief.md\` and follow it.`)).toEqual({ run: RUN, role: 'reviewer' })
  // As the workflow has it, for existing code and for a change.
  expect(partOf(`Read ${RUN}/brief.md and follow it, with these changes.\nYou are`)).toEqual({ run: RUN, role: 'reviewer' })
  expect(partOf(`You are one of 5.\n\nRead \`${RUN}/brief.md\` and follow it.`)).toEqual({ run: RUN, role: 'reviewer' })
  expect(partOf(`You are an independent verifier.\nThe findings are of the review in \`${RUN}\`.\nTry`)).toEqual({ run: RUN, role: 'verifier' })
  expect(partOf(`Read \`C:/work/p/.adversarial-review/20260101T000000Z-aaa/brief.md\` and follow it.`)?.run).toBe('C:/work/p/.adversarial-review/20260101T000000Z-aaa')
})

test('an agent that only works with a review is none of it', () => {
  for (const prompt of [
    `Fix the findings in ${RUN}/findings.jsonl.`,
    `Look at ${RUN}/brief.md and tell me what it says.`,
    `Do not read ${RUN}/brief.md and follow it.`,
    'Read /work/brief.md and follow it.',
    '',
  ]) {
    expect(partOf(prompt)).toBe(null)
  }
})

test('only a whole folder names a run', () => {
  expect(isRunFolder(RUN)).toBe(true)
  for (const run of ['20260101T000000Z-aaa', '.adversarial-review/20260101T000000Z-aaa', `${RUN}/report.html`, undefined, 7]) expect(isRunFolder(run)).toBe(false)
})
