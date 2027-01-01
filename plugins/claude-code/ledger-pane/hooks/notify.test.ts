import { describe, expect, test } from 'claude-code/testing'

import type { DecisionItem } from '../types'
import { GAP_MS, WAIT_MS, askText, isDue, isFromPerson, answerWords, isOurs, isSendableBy, isWaiting, notificationsIn, notificationsWords, pushText, readSteps, sentBy, stepsWords, wakeText } from './notify.ts'

/** An open decision with this question. */
const decision = (title: string, overrides: Partial<DecisionItem> = {}): DecisionItem =>
  ({ id: 'D-AAAA', kind: 'decision', status: 'open', title, answer: null, held: null, ...overrides }) as DecisionItem

test('only words of its own are for the notifications', () => {
  expect(['notifications', ' Notifications OFF ', 'notification on'].map(notificationsIn)).toEqual(['say', 'off', 'on'])
  for (const other of ['', 'on', 'off', 'notifications now', 'notifications off please']) expect(notificationsIn(other)).toBeNull()
  expect(notificationsWords(true)).toContain('/ledger notifications off')
  expect(notificationsWords(true)).toContain('woken')
  expect(notificationsWords(false)).toContain('/ledger notifications on')
})

test('what became of the last ones is kept, and said in words', () => {
  const at = new Date(2026, 11, 31, 8, 59, 7).getTime()
  const steps = [{ at, decisions: ['D-AAAA', 'D-BBBB'], what: 'Handed to Claude Code.' }]
  expect(readSteps(JSON.stringify(steps))).toEqual(steps)
  for (const other of ['', '{', 'null', '{}', '[null]', '[{"at":"x"}]']) expect(() => readSteps(other)).toThrow()
  expect(stepsWords(steps)).toBe('The last of this chat:\n- 12-31 08:59:07 D-AAAA, D-BBBB: Handed to Claude Code.')
  expect(stepsWords([])).toContain('no decision')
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

test('one that Claude sends is known by how it ends', () => {
  for (const message of [pushText([decision('a')]), pushText([decision('a'), decision('b')]), 'Is it a? Type /ledger decisions\n', ...['.', '"', "'", '`', '”', '.”\n'].map(end => `Is it a? Type /ledger decisions${end}`), 'Is it a? Type `/ledger decisions`.']) expect(isOurs(message)).toBe(true)
  for (const other of ['The build is done', 'Type /ledger decisions, then go on', 'Type /ledger decisions. Then go on.', '', undefined, 7]) expect(isOurs(other)).toBe(false)
})

test('Claude is given the message by itself, as it is asked and as it is woken', () => {
  for (const text of [askText('m · x'), wakeText('m · x', ['D-AAAA'])]) {
    expect(text.split('\n')).toContain('m · x')
    expect(text).toContain('PushNotification once, with the status "proactive"')
  }
  const waking = wakeText('m', ['D-AAAA', 'D-BBBB'])
  expect(waking).toContain('Nothing else is to be done')
  // Read late, it has to hold too.
  expect(waking).not.toContain('not been told')
  expect(waking).toMatch(/unless you sent one with the message below, or .*then nothing is to be done\. .*PushNotification once/)
  expect(waking).toContain('for D-AAAA, D-BBBB, since')
  // One that did not go out told nobody.
  expect(waking).toContain('One that was answered "Not sent" does not count')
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

// A rule or a single refusal says nothing of the next call.
test('whether one can be sent here is taken only from an answer that shows it', () => {
  expect(isSendableBy({ result: { pushSent: true } })).toBe(true)
  for (const disabledReason of ['config_off', 'no_transport']) expect(isSendableBy({ result: { pushSent: false, disabledReason } })).toBe(false)
  for (const other of [{ result: { pushSent: false, disabledReason: 'user_present' } }, { result: { pushSent: false } }, { deny: 'no' }, null]) expect(isSendableBy(other)).toBeNull()
})
