import { describe, expect, test } from 'claude-code/testing'

import type { Question } from '../types'
import { dueFor, isAnothers, newFrom, readSign, toldText, waitsFor } from './telling.ts'
import type { ChatSign } from './telling.ts'

const AT = '2026-10-22T12:00:00.000Z'
const question = (overrides: Partial<Question> = {}): Question => ({
  project: '/work/app',
  id: 'Q-4KD2',
  topic: 'T-0001',
  chat: null,
  said: [{ who: 'person', words: 'Why?', isAsking: false, at: AT }],
  isUrgent: false,
  waits: true,
  isNew: false,
  bead: null,
  planRow: null,
  toldTo: null,
  told: 0,
  isTold: false,
  isHeld: false,
  createdAt: AT,
  closedAt: null,
  ...overrides,
})
const chat = (id: string, overrides: Partial<ChatSign> = {}): ChatSign => ({ id, project: '/work/app', at: 0, carries: [], topic: 'T-0001', used: 5, leads: false, since: null, attended: true, lastTurn: null, process: null, ...overrides })

describe('which chat gets a question', () => {
  const me = chat('me')
  const isDue = (overrides: Partial<Question>, others: readonly ChatSign[] = [], own: ChatSign = me, again: readonly string[] = []): boolean =>
    dueFor([question(overrides)], own, others, new Set(again)).length === 1

  test('is one of its topic, and for one in none any of the project', () => {
    expect(isDue({})).toBe(true)
    expect(isDue({ topic: null })).toBe(true)
    expect(isDue({ topic: 'T-0002' })).toBe(false)
    expect(isDue({ topic: null, project: '/work/other' })).toBe(false)
    expect(isDue({ waits: false })).toBe(false)
  })

  test('is the one that coordinates, else the one used last', () => {
    expect(isDue({}, [chat('other', { used: 9 })])).toBe(false)
    expect(isDue({}, [chat('other', { used: 3 })])).toBe(true)
    expect(isDue({}, [chat('other', { used: 3, leads: true })])).toBe(false)
    expect(isDue({}, [chat('other', { used: 9, topic: 'T-0002' })])).toBe(true)
    // One in no topic is before one in some, for a question in none.
    expect(isDue({ topic: null }, [chat('other', { used: 3, topic: null })])).toBe(false)
    // Nobody has used it yet, or its plugin gives no questions.
    expect(isDue({}, [chat('other', { used: null })])).toBe(true)
    // At one moment it is still only one of the two.
    expect(isDue({}, [chat('other')])).toBe(true)
    expect(isDue({}, [me], chat('other'))).toBe(false)
  })

  test('is the one that it was written to, and no other', () => {
    expect(isDue({ chat: 'me', topic: 'T-0002' }, [chat('other', { used: 9, topic: 'T-0002', leads: true })])).toBe(true)
    // Passed on with the work, it stays with the one that has it, while that is there, and what is new on it goes on.
    const given = { chat: 'me', toldTo: 'other', isTold: true, topic: 'T-0002' }
    expect(isDue(given, [chat('other')])).toBe(false)
    expect(isDue(given)).toBe(true)
    expect(isDue({ ...given, isTold: false }, [chat('other')])).toBe(true)
    expect(isDue({ chat: 'other', toldTo: 'me', isTold: true }, [chat('other')], me, ['Q-4KD2'])).toBe(true)
    // Also under a name it had before.
    expect(isDue({ chat: 'old' }, [], chat('me', { carries: ['old'] }))).toBe(true)
    expect(isDue({ chat: 'other' }, [chat('other')])).toBe(false)
    // Closed, it may be opened again.
    expect(isDue({ chat: 'other', topic: null })).toBe(false)
    expect(isDue({ chat: 'me', project: '/work/other' })).toBe(false)
    expect(waitsFor(question({ chat: 'other' }), me, [], new Map())).toContain('the chat that the person wrote it to')
    expect(waitsFor(question({ chat: 'me' }), me, [], new Map())).toBe(null)
  })

  test('is told once, and again when it lost it or the person wrote more', () => {
    expect(isDue({ toldTo: 'me', isTold: true })).toBe(false)
    expect(isDue({ toldTo: 'me', isTold: true }, [], me, ['Q-4KD2'])).toBe(true)
    expect(isDue({ toldTo: 'me', isTold: false })).toBe(true)
    // Another has it while it is open, also under the name it had before.
    expect(isDue({ toldTo: 'other', isTold: true }, [chat('other', { used: 1 })])).toBe(false)
    expect(isDue({ toldTo: 'before', isTold: true }, [chat('other', { used: 1, carries: ['before'] })])).toBe(false)
    expect(isDue({ toldTo: 'before', isTold: true }, [], chat('me', { carries: ['before'] }))).toBe(false)
    expect(isDue({ toldTo: 'other', isTold: true })).toBe(true)
  })

  test('is never one in the background that nobody has come to', () => {
    const worker = chat('worker', { used: 9, leads: true, attended: false })
    expect(isDue({}, [worker])).toBe(true)
    expect(isAnothers(me, [worker], question())).toBe(false)
    // What it was told goes to one that the person uses, though it is open.
    expect(isDue({ toldTo: 'worker', isTold: true }, [worker])).toBe(true)
    expect(isDue({ toldTo: 'worker', isTold: false }, [worker])).toBe(true)
    expect(newFrom(question({ toldTo: 'worker', told: 1 }), chat('me', { since: AT }), new Set())).toBe(0)
    // It is due nothing itself, whatever it was told or was written to it.
    for (const one of [{}, { toldTo: 'worker', isTold: true }, { chat: 'worker' }]) expect(isDue(one, [], worker, ['Q-4KD2'])).toBe(false)
    expect(waitsFor(question(), worker, [], new Map())).toContain('a chat that the person uses, not for you')
    expect(waitsFor(question({ chat: 'worker' }), worker, [], new Map())).toContain('a chat that the person uses, not for you')
    // One written to it waits for it alone.
    expect(isDue({ chat: 'worker' }, [worker])).toBe(false)
    // A plugin that does not say has its chat count as used.
    expect(isDue({}, [chat('other', { used: 9, attended: null })])).toBe(false)
    expect(isDue({}, [], chat('me', { attended: null }))).toBe(true)
  })

  test('may look one up and have it, or is told for whom it waits', () => {
    const names = new Map([['T-0001', 'export']])
    const whose = (overrides: Partial<Question>, others: readonly ChatSign[] = [], own: ChatSign = me) => waitsFor(question(overrides), own, others, names)
    expect(whose({})).toBeNull()
    expect(whose({ toldTo: 'me', isTold: true })).toBeNull()
    expect(whose({}, [], chat('me', { topic: null }))).toContain('a chat in topic export')
    expect(whose({ topic: null }, [chat('other', { used: 9, topic: null })])).toContain('another open chat')
    expect(whose({ toldTo: 'other', isTold: true }, [chat('other', { used: 1 })])).toContain('another open chat')
    expect(whose({ waits: false }, [chat('other', { used: 9 })])).toBeNull()
  })

  test('is told by its sign, while that is new and whole', () => {
    const text = JSON.stringify({ project: '/work/app', at: 1_000, carries: ['x'], topic: 'T-0001', used: 5, leads: true, since: AT })
    expect(readSign('a', text, 50_000)).toEqual({ id: 'a', project: '/work/app', at: 1_000, carries: ['x'], topic: 'T-0001', used: 5, leads: true, since: AT, attended: null, lastTurn: null, process: null })
    expect(readSign('a', text, 101_000)).toBeNull()
    expect(readSign('a', '{', 1_000)).toBeNull()
    // From a plugin that tells no more than that it is open.
    expect(readSign('a', '{"project":"/work/app","at":1000}', 1_000)).toMatchObject({ used: null, leads: false, topic: null, since: null, attended: null })
    expect(readSign('a', '{"project":"/work/app","at":1000,"attended":false}', 1_000)).toMatchObject({ attended: false })
    expect(readSign('a', '{"project":"/work/app","at":1000,"process":"4711"}', 1_000)).toMatchObject({ process: '4711' })
    expect(readSign('a', '{"project":"/work/app","at":1000,"process":4711}', 1_000)).toMatchObject({ process: null })
    // What a chat that nobody uses keeps for itself is no turn for the others.
    expect(readSign('a', '{"project":"/work/app","at":1000,"used":null,"lastTurn":7}', 1_000)).toMatchObject({ used: null, lastTurn: 7 })
  })
})

test('what Claude is told has every word, and says that it is no order', () => {
  const said = [...question().said, { who: 'agent' as const, words: 'Which?', isAsking: true, at: AT }, { who: 'person' as const, words: 'The old.', isAsking: false, at: AT }]
  const text = toldText([question({ said }), question({ id: 'Q-8MW1', topic: null })], 'at a pause', () => 0, new Map([['T-0001', 'export']]))
  expect(text).toContain('2 questions')
  expect(text).toContain('Q-4KD2 (topic export): Why?\n(You: Which?)\nThe old.')
  expect(text).toContain('Q-8MW1: Why?')
  expect(text).toContain('no order')
  expect(toldText([question()], 'at once')).toContain('a question down for you in the ledger as urgent')
})

describe('a question that goes on', () => {
  const at = (hour: number): string => `2026-10-22T${hour}:00:00.000Z`
  const said = [
    { who: 'person' as const, words: 'Why?', isAsking: false, at: at(12) },
    { who: 'agent' as const, words: 'So.', isAsking: false, at: at(13) },
    { who: 'person' as const, words: 'And then?', isAsking: false, at: at(15) },
  ]
  const goes = question({ said, toldTo: 'me', told: 2 })
  const from = (own: Partial<ChatSign>, one: Question = goes, again: readonly string[] = []): number => newFrom(one, chat('me', own), new Set(again))

  test('is given from where the chat was told it, while it still has that', () => {
    expect(from({ since: at(11) })).toBe(2)
    // Compacted since, or it does not say.
    expect(from({ since: at(14) })).toBe(0)
    expect(from({})).toBe(0)
    // It was told more than went in, or another was told.
    expect(from({ since: at(11) }, goes, ['Q-4KD2'])).toBe(0)
    expect(from({ since: at(11) }, { ...goes, toldTo: 'other' })).toBe(0)
    expect(from({ since: at(11) }, { ...goes, told: 0 })).toBe(0)
    // Nothing is new: given again, it is given whole.
    expect(from({ since: at(11) }, { ...goes, told: 3 })).toBe(0)
  })

  test('says which it is and where the rest is', () => {
    const text = toldText([goes], 'at a pause', () => 2)
    expect(text).toContain('Q-4KD2 (topic T-0001), new since you were last given it (query_ledger with this id gives all of it): And then?')
    expect(text).not.toContain('Why?')
  })
})
