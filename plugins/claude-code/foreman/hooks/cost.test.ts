import { expect, test } from 'claude-code/testing'

import { Meter } from './cost.ts'

const WEEK = [{ kind: 'seven_day' }]

test('a cost counts once it grows with no limit of a subscription named', () => {
  const meter = new Meter()
  expect(meter.read({ usd: 0 }, [], 1)).toBe(undefined)
  expect(meter.isBilled).toBe(false)
  expect(meter.read({ usd: 0.5 }, [], 2)).toEqual({ usd: 0.5, since: 0, run: 1, is_unsure: false })
  // What a gateway lets a person spend is no subscription.
  expect(meter.read({ usd: 0.7, hasUnknownPrice: true }, [{ kind: 'spend_limit' }], 3)).toEqual({ usd: 0.7, since: 0, run: 1, is_unsure: true })
})

test('a resumed session of a subscription is never taken for one that is billed', () => {
  const meter = new Meter()
  // Its old amount is there before any limit is named.
  expect(meter.read({ usd: 40 }, [], 1)).toBe(undefined)
  expect(meter.read({ usd: 41 }, WEEK, 2)).toBe(undefined)
  expect(meter.isBilled).toBe(false)
})

test('a total that begins anew is counted from nothing, and none is no cost', () => {
  const meter = new Meter()
  meter.read({ usd: 5 }, [], 1)
  expect(meter.read({ usd: 6 }, [], 2)?.since).toBe(5)
  expect(meter.read({ usd: 1 }, [], 3)).toEqual({ usd: 1, since: 0, run: 3, is_unsure: false })
  expect(new Meter().read(undefined, [], 1)).toBe(undefined)
})
