import { describe, expect, test } from 'claude-code/testing'

import { goalsOf, labels } from './links.ts'

// What is a link and what is not: the shared cases, in `integration/`.
describe('the links in a text', () => {
  test('of some texts are given once each', () => {
    const texts = ['See [the design](docs/a.md:40).', 'It is [here](docs/a.md:40), and at https://x.test/a.']
    expect(goalsOf(texts)).toEqual([
      { words: 'the design', goal: { kind: 'file', target: 'docs/a.md:40' } },
      { words: 'https://x.test/a', goal: { kind: 'web', target: 'https://x.test/a' } },
    ])
  })

  // Anybody may write an issue, and the pane reads it anew for each drawing.
  test('are read at once where there are many beginnings', () => {
    const round = (text: string): string => text.repeat(50_000 / text.length)
    const texts = [`https://x.test/${round(')')}`, round('[a]('), round('[a](<'), round('`a` ['), round('['), round('[a](.a'), round('https://)'), round('` `` '), `[a](.${round('a')}!)`, round('[a](b "'), `[a](b${round(' ')}`]
    const begun = Date.now()
    for (const text of texts) labels(text)
    // Far more than it takes, as this may be a slow computer's test.
    expect(Date.now() - begun).toBeLessThan(5000)
  })
})
