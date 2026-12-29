import { expect, test } from 'claude-code/testing'

import { SEEN_EVERY_MS, Watch, isEmptyWait, runsOf } from './watch.ts'
import type { Listed } from './watch.ts'

const WAIT = 'This agent has not reported yet: it is waiting on its own background work and will deliver its report through SubagentHandback when that finishes.\n'

const sized = (id: string, tokenCount: number, taskStatus = 'running'): Listed => ({ ...listed(id, tokenCount, taskStatus), contextWindowSize: 1000 })

const listed = (id: string, tokenCount: number, taskStatus = 'running'): Listed => ({ id, description: '', cwd: '/w', tokenCount, status: taskStatus, taskStatus })

test('only the fixed notice is an empty wait', () => {
  expect(isEmptyWait('completed', WAIT)).toBe(true)
  // The agent's own words, other wording, and an agent that failed all count as news.
  for (const text of [`${WAIT}I found a bug.`, 'I am waiting on my own background work.', `Note: ${WAIT}`, '', 'This agent has not reported yet.']) {
    expect(isEmptyWait('completed', text)).toBe(false)
  }
  expect(isEmptyWait('failed', WAIT)).toBe(false)
  expect(isEmptyWait('stopped', WAIT)).toBe(false)
})

test('an agent that uses tokens gives a sign of life, passed on once a minute', () => {
  const watch = new Watch()
  watch.began('a', 0)
  expect(watch.look([listed('a', 10)], 5000)).toEqual([])
  expect(watch.look([listed('a', 20)], SEEN_EVERY_MS)).toEqual([{ what: 'seen', ids: ['a'] }])
  expect(watch.look([listed('a', 30)], SEEN_EVERY_MS + 5000)).toEqual([])
  // Without new tokens it is silent, however long it runs.
  expect(watch.look([listed('a', 30)], 10 * SEEN_EVERY_MS)).toEqual([])
})

test('an agent that is stopped or fails is told of once', () => {
  const watch = new Watch()
  watch.began('a', 0)
  watch.began('b', 0)
  const both = [listed('a', 0, 'killed'), listed('b', 0, 'failed')]
  expect(watch.look(both, 1)).toEqual([
    { what: 'ended', id: 'a', how: 'stopped', has_reported: false },
    { what: 'ended', id: 'b', how: 'failed', has_reported: false },
  ])
  expect(watch.look(both, 2)).toEqual([])
})

test('an agent that ended wakes only by working anew', () => {
  const watch = new Watch()
  watch.began('a', 0)
  watch.look([listed('a', 10)], 1)
  watch.ended('a')
  // The last it used, told late.
  expect(watch.look([listed('a', 50)], 2 * SEEN_EVERY_MS)).toEqual([])
  expect(watch.look([listed('a', 50)], 3 * SEEN_EVERY_MS)).toEqual([])
  expect(watch.look([listed('a', 60)], 4 * SEEN_EVERY_MS)).toEqual([{ what: 'woke', id: 'a' }])
  expect(watch.look([listed('a', 70)], 5 * SEEN_EVERY_MS)).toEqual([{ what: 'seen', ids: ['a'] }])
})

test('an agent that ends again without a report is told of, and not at once', () => {
  const watch = new Watch()
  watch.began('a', 0)
  watch.ended('a')
  watch.began('a', 1)
  const done = [listed('a', 10, 'completed')]
  // The first look sees its last tokens; the report may still come.
  for (const at of [2, 3, 4]) expect(watch.look(done, at)).toEqual([])
  expect(watch.look(done, 5)).toEqual([{ what: 'ended', id: 'a', how: 'completed', has_reported: false }])
  expect(watch.look(done, 6)).toEqual([])
})

test('an agent whose own work still runs has not ended', () => {
  const watch = new Watch()
  watch.began('a', 0)
  const waiting = [{ ...listed('a', 10, 'completed'), status: 'waiting' }]
  for (let at = 1; at < 9; at++) expect(watch.look(waiting, at)).toEqual([])
})

test('an agent that is listed no more has ended', () => {
  const watch = new Watch()
  watch.began('a', 0)
  watch.look([listed('a', 10)], 1)
  expect(watch.look([], 2)).toEqual([])
  // Once missing says nothing.
  expect(watch.look([listed('a', 10)], 3)).toEqual([])
  expect(watch.look([], 4)).toEqual([])
  expect(watch.look([], 5)).toEqual([])
  expect(watch.look([], 6)).toEqual([{ what: 'ended', id: 'a', how: 'gone', has_reported: false }])
  expect(watch.look([], 7)).toEqual([])
})

test('the size of a context is told as it changes by a part of the window, and at the end', () => {
  const watch = new Watch()
  watch.began('a', 0)
  const told = (tokens: number) => [{ what: 'sizes', sizes: [{ id: 'a', tokens, window: 1000 }] }]
  expect(watch.look([sized('a', 100)], 1)).toEqual(told(100))
  expect(watch.look([sized('a', 119)], 2)).toEqual([])
  expect(watch.look([sized('a', 120)], 3)).toEqual(told(120))
  // It compacted itself.
  expect(watch.look([sized('a', 30)], 4)).toEqual(told(30))
  expect(watch.size(sized('a', 31))).toEqual(told(31))
  expect(watch.size(sized('a', 31))).toEqual([])
  // Where Claude Code does not say how large the window is, nothing is told.
  expect(watch.look([listed('a', 500)], 5)).toEqual([])
  expect(watch.look([sized('a', 501, 'killed')], 6)).toEqual([...told(501), { what: 'ended', id: 'a', how: 'stopped', has_reported: false }])
})

test('an agent of before the plugin was loaded is not guessed at', () => {
  expect(new Watch().look([listed('a', 10, 'killed')], 1)).toEqual([])
})

test('what an agent costs is told where it changed, also after its end', () => {
  const watch = new Watch()
  watch.began('a', 0)
  const priced = (usd: number, status = 'running'): Listed => ({ ...listed('a', 10, status), cost: { usd } })
  expect(watch.costs([priced(0.2), { ...listed('b', 1), cost: { usd: 9 } }])).toEqual([{ what: 'costs', costs: [{ id: 'a', usd: 0.2 }] }])
  expect(watch.costs([priced(0.2)])).toEqual([])
  watch.ended('a')
  expect(watch.costs([priced(0.3, 'completed')])).toEqual([{ what: 'costs', costs: [{ id: 'a', usd: 0.3 }] }])
})

test('an agent that handed in and left something running is told of, and again once that is over', () => {
  const watch = new Watch()
  const waits: Listed = { ...listed('a', 10, 'completed'), status: 'waiting' }
  watch.began('a', 0)
  // Its report is not in yet.
  expect(watch.look([waits], 1)).toEqual([])
  watch.ended('a')
  expect(watch.look([waits], 2)).toEqual([{ what: 'left', id: 'a', is_running: true }])
  expect(watch.look([waits], 3)).toEqual([])
  expect(watch.look([listed('a', 10, 'completed')], 4)).toEqual([{ what: 'left', id: 'a', is_running: false }])
  // One that had handed in before the plugin was loaded.
  watch.hadLeft('b', 5)
  expect(watch.look([{ ...waits, id: 'b' }], 6)).toEqual([])
  expect(watch.look([listed('b', 10, 'completed')], 7)).toEqual([{ what: 'left', id: 'b', is_running: false }])
})

test('what runs in the background is named by what it was started as, agents left out', () => {
  expect(
    runsOf([
      { id: 'b1', type: 'shell', description: 'Watch the tests' },
      { id: 'a1', type: 'subagent', description: 'Review' },
      { id: 'm1', type: 'monitor', description: ' ' },
    ]),
  ).toEqual([
    { id: 'b1', what: 'Watch the tests' },
    { id: 'm1', what: 'monitor' },
  ])
})
