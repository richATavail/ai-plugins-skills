import { describe, expect, test } from 'claude-code/testing'

import type { DecisionItem } from '../types'
import { GAP_MS, WAIT_MS, isDue, isFromPerson, answerWords, isWaiting, lastOneWords, notificationsIn, notificationsWords, pushText, readLastOne, sentBy } from './notify.ts'

/** An open decision with this question. */
const decision = (title: string, overrides: Partial<DecisionItem> = {}): DecisionItem =>
  ({ id: 'D-AAAA', kind: 'decision', status: 'open', title, answer: null, held: null, ...overrides }) as DecisionItem

test('only words of its own are for the notifications', () => {
  expect(['notifications', ' Notifications OFF ', 'notification on'].map(notificationsIn)).toEqual(['say', 'off', 'on'])
  for (const other of ['', 'on', 'off', 'notifications now', 'notifications off please']) expect(notificationsIn(other)).toBeNull()
  expect(notificationsWords(true)).toContain('/ledger notifications off')
  expect(notificationsWords(false)).toContain('/ledger notifications on')
})

test('what became of the last one is kept, and said in words', () => {
  const at = new Date(2026, 11, 31, 8, 59).getTime()
  const last = { at, chat: 's1', decisions: ['D-AAAA', 'D-BBBB'], answer: 'Mobile push requested.' }
  expect(readLastOne(JSON.stringify(last))).toEqual(last)
  for (const other of ['', '{', 'null', '[]', '{"at":"x"}']) expect(readLastOne(other)).toBeNull()
  expect(lastOneWords(last, 's1')).toBe('The last one was tried on 2026-12-31 at 08:59, in this chat, for D-AAAA, D-BBBB. What came of it: Mobile push requested.')
  expect(lastOneWords(last, 's2')).toContain('in another chat')
  expect(lastOneWords(null, 's1')).toBe('None was tried yet.')
  expect(answerWords({ result: {}, text: 'Not sent.' })).toBe('Not sent.')
  expect(answerWords({ deny: 'by a rule' })).toBe('Refused: by a rule')
  expect(answerWords(undefined)).toBe('nothing')
  expect(answerWords({ result: { pushSent: true } })).toContain('pushSent')
})

test('one is due after a while, and the next long after it', () => {
  expect(isDue(WAIT_MS - 1, 0, null)).toBe(false)
  expect(isDue(WAIT_MS, 0, null)).toBe(true)
  expect(isDue(WAIT_MS * 2, WAIT_MS, { at: 0, restMs: GAP_MS })).toBe(false)
  expect(isDue(GAP_MS, WAIT_MS, { at: 0, restMs: GAP_MS })).toBe(true)
})

test('only what the person wrote themselves is theirs', () => {
  for (const kind of ['composer', 'bridge', 'sdk', 'slack-ping'] as const) expect(isFromPerson({ kind })).toBe(true)
  for (const kind of ['task-notification', 'scheduled-trigger', 'peer', 'peer-send-message', 'coordinator', 'unclassified'] as const) {
    expect(isFromPerson({ kind })).toBe(false)
  }
  expect(isFromPerson({ kind: 'plugin', name: 'other', asUser: true })).toBe(false)
  expect(isFromPerson(undefined)).toBe(false)
})

describe('what the phone shows', () => {
  test('one decision by its question, several by their number', () => {
    expect(pushText([decision('Which [store](docs/a.md)\nis it?')])).toBe('A decision waits for you: Which store is it? · Type /ledger decisions')
    expect(pushText([decision('a'), decision('b')])).toBe('2 decisions wait for you. Type /ledger decisions')
  })

  test('a long question is cut to what a phone shows', () => {
    const text = pushText([decision('long '.repeat(90))])
    expect(text.length).toBeLessThan(200)
    expect(text).toContain('/ledger decisions')
  })
})

test('what was answered, held or settled waits for nobody', () => {
  expect(isWaiting(decision('a'))).toBe(true)
  expect(isWaiting(decision('a', { status: 'resolved' }))).toBe(false)
  expect(isWaiting(decision('a', { answer: { kind: 'option', option: 'x', at: '' } as DecisionItem['answer'] }))).toBe(false)
  expect(isWaiting(decision('a', { held: { kind: 'option', option: 'x', at: '', stands: true } as DecisionItem['held'] }))).toBe(false)
})

test('it is tried again only where the person is at the terminal', () => {
  expect(sentBy({ result: { pushSent: true, localSent: false } })).toBe('sent')
  expect(sentBy({ result: { pushSent: false, localSent: true } })).toBe('sent')
  expect(sentBy({ result: { pushSent: false, disabledReason: 'user_present' } })).toBe('later')
  for (const other of [{ result: { disabledReason: 'config_off' } }, { result: { disabledReason: 'no_transport' } }, { deny: 'no' }, null]) expect(sentBy(other)).toBe('never')
})
