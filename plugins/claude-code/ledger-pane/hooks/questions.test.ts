import { describe, expect, test } from 'claude-code/testing'

import type { Question, QuestionWords } from '../types'
import { ageLabel, answerRequest, beadOf, changeable, isLate, questionDetail, questionLine, questionRow, questionState, questionText, replyWords, secondsSince, typedQuestion, whoGets } from './questions.ts'

const AT = '2026-10-22T12:00:00.000Z'
const said = (who: 'person' | 'agent', words: string, isAsking = false): QuestionWords => ({ who, words, isAsking, at: AT })
const question = (overrides: Partial<Question> = {}): Question => ({
  project: '/work/app',
  id: 'Q-4KD2',
  topic: null,
  said: [said('person', 'Why two copies\nof the reader?')],
  isUrgent: false,
  waits: true,
  isNew: false,
  chat: null,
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

describe('how a question stands', () => {
  test('is told in a word', () => {
    const answered = [said('person', 'Why?'), said('agent', 'So.')]
    const cases: [Partial<Question>, string][] = [
      [{}, 'waits'],
      [{ isUrgent: true }, 'waits, urgent'],
      [{ waits: false, said: answered }, 'answered'],
      [{ waits: false, said: [said('person', 'Why?'), said('agent', 'Which?', true)] }, 'asked back'],
      [{ waits: false, bead: 'ws-1' }, 'became a bead'],
      [{ waits: false, bead: 'ws-1', said: answered }, 'answered'],
      // Written on while it was answered: the answer is last, and it waits all the same.
      [{ waits: true, said: answered }, 'waits'],
      [{ waits: false, closedAt: AT }, 'closed'],
    ]
    for (const [overrides, state] of cases) expect(questionState(question(overrides))).toBe(state)
  })

  test('is one line in a list, and whole by itself', () => {
    const one = question({ bead: 'ws-1', planRow: 'P-2 D', waits: true })
    expect(questionLine(one)).toBe('Q-4KD2  question  waits  Why two copies of the reader? (ws-1, plan P-2 D)')
    expect(questionText({ ...one, said: [...one.said, said('agent', 'Which one?', true), said('person', 'The old.')] }).split('\n')).toEqual([
      'Q-4KD2  question  waits',
      'The person, Oct 22: Why two copies',
      'of the reader?',
      'Asked back, Oct 22: Which one?',
      'The person, Oct 22: The old.',
      'Became ws-1, plan P-2 D',
      'It waits for you: answer it with answer_question, id Q-4KD2.',
    ])
  })
})

describe('the answer_question tool', () => {
  test('takes an answer, a question back, or a bead', () => {
    expect(answerRequest({ id: ' q-4kd2 ', answer: ' Yes. ' })).toEqual({ id: 'Q-4KD2', said: { words: 'Yes.', isAsking: false }, bead: null })
    expect(answerRequest({ id: 'Q-4KD2', ask_back: 'Which?' })).toEqual({ id: 'Q-4KD2', said: { words: 'Which?', isAsking: true }, bead: null })
    expect(answerRequest({ id: 'Q-4KD2', bead: 'ws-1' })).toEqual({ id: 'Q-4KD2', said: null, bead: 'ws-1' })
  })

  test('refuses the rest, and says that it cannot close one', () => {
    for (const [input, why] of [
      [{ answer: 'Yes' }, 'id must be'],
      [{ id: 'D-4KD2', answer: 'Yes' }, 'id must be'],
      [{ id: 'Q-4KD2' }, 'only the person closes one'],
      [{ id: 'Q-4KD2', status: 'closed' }, 'only the person closes one'],
      [{ id: 'Q-4KD2', answer: '  ' }, 'only the person closes one'],
      [{ id: 'Q-4KD2', answer: 3 }, 'must be text'],
      [{ id: 'Q-4KD2', answer: 'Yes', ask_back: 'Which?' }, 'not both'],
      [{ id: 'Q-4KD2', bead: '--help' }, 'bead must be'],
    ] as const) {
      const read = answerRequest(input)
      expect('refusal' in read ? read.refusal : '').toContain(why)
    }
  })

  test('says what became of it', () => {
    expect(replyWords('Q-1', { kind: 'taken' }, false)).toEqual({ result: 'Answered Q-1. The person sees it in the ledger, and closes it.' })
    expect('result' in replyWords('Q-1', { kind: 'more', words: ['And why?'] }, false)).toBe(true)
    expect('deny' in replyWords('Q-1', { kind: 'closed' }, false)).toBe(true)
    expect('deny' in replyWords('Q-1', { kind: 'missing' }, false)).toBe(true)
  })
})

describe('a question in the pane', () => {
  const NOW = Date.parse(AT) + 7_300_000

  test('has a row with how it stands, what it became and since when', () => {
    const answered = [said('person', 'Why?'), said('agent', 'So.')]
    const cases: [Partial<Question>, string, string][] = [
      [{}, '', '? Q-4KD2 Why two copies of the reader?  [waits · 2 h]'],
      [{ isUrgent: true }, '', '! Q-4KD2 Why two copies of the reader?  [urgent · 2 h]'],
      [{ waits: false, isNew: true, said: answered }, '', '✓ Q-4KD2 Why?  [new · answered · 2 h]'],
      [{ waits: false, said: answered, bead: 'ws-1', planRow: 'P-2 D' }, 'open', '✓ Q-4KD2 Why?  [answered · ws-1, open · plan P-2 D · 2 h]'],
      [{ waits: false, bead: 'ws-1' }, '', '✓ Q-4KD2 Why two copies of the reader?  [a bead · ws-1 · 2 h]'],
      [{ waits: false, said: [...answered, said('agent', 'Which?', true)] }, '', '? Q-4KD2 Why?  [asks you · 2 h]'],
      [{ waits: false, closedAt: AT }, '', '✓ Q-4KD2 Why two copies of the reader?  [closed]'],
    ]
    for (const [overrides, status, row] of cases) expect(questionRow(question(overrides), status, NOW)).toBe(row)
  })

  test('waits since the first of the words without an answer, and is late after a day', () => {
    const at = (words: string, who: 'person' | 'agent', seconds: number): QuestionWords => ({ ...said(who, words), at: new Date(NOW - seconds * 1000).toISOString() })
    const one = question({ said: [at('a', 'person', 900_000), at('b', 'agent', 800_000), at('c', 'person', 90_000), at('d', 'person', 5)] })
    expect(secondsSince(one, NOW)).toBe(90_000)
    expect(isLate(one, NOW)).toBe(true)
    expect(isLate({ ...one, waits: false }, NOW)).toBe(false)
    expect([0, 60, 7199, 90_000, 200_000].map(ageLabel)).toEqual(['now', '1 min', '1 h', '1 day', '2 days'])
  })

  test('is told whole, with who gets it while it waits', () => {
    const gets = whoGets(true, null, false)
    expect(gets).toBe('This chat gets it, with its next message or once it is idle for 2 minutes.')
    expect(whoGets(false, 'export', true)).toContain('topic export gets it, at once')
    expect(whoGets(false, 'export', false, true)).toContain('or once that is open again')
    const waiting = questionDetail(question({ said: [said('person', 'Why?'), said('agent', 'Which?', true), said('person', 'That.')] }), '', gets)
    expect(waiting).toContain('The agent asks, Oct 22:\nWhich?')
    expect(waiting).toContain('You, Oct 22:\nThat.')
    expect(waiting).toContain(gets)
    expect(questionDetail(question({ waits: false, bead: 'ws-1' }), 'open', gets)).not.toContain(gets)
  })

  test('is urgent when it begins with an exclamation mark, and nothing is no question', () => {
    expect(typedQuestion(' Why? ')).toEqual({ words: 'Why?', isUrgent: false })
    expect(typedQuestion(' ! Why!')).toEqual({ words: 'Why!', isUrgent: true })
    expect([typedQuestion('  '), typedQuestion(' ! ')]).toEqual([null, null])
  })

  test('gives its bead a title of one line and all that was said', () => {
    const one = question({ said: [said('person', 'Could it\ntake a date?'), said('agent', 'Yes.')] })
    expect(beadOf(one)).toEqual({
      title: 'Could it take a date?',
      description: 'Could it\ntake a date?\n\nThe agent: Yes.\n\nAsked in the session ledger as Q-4KD2.',
    })
  })

  test('an agent is not shown what the person is rewriting', () => {
    const one = question({ isHeld: true, told: 0, said: [said('person', 'Wyh?')] })
    expect(questionLine(one)).not.toContain('Wyh?')
    expect(questionText(one)).not.toContain('Wyh?')
    expect(questionText(one)).not.toContain('answer it with')
    const more = question({ isHeld: true, told: 1, said: [said('person', 'Why?'), said('person', 'And taht?')] })
    expect(questionText(more)).toContain('Why?')
    expect(questionText(more)).not.toContain('taht')
    expect(questionText(more)).toContain('answer it with')
    expect(questionDetail(more, '', 'gets')).toContain('And taht?')
    expect(changeable(more)).toBe('And taht?')
    expect(changeable({ ...more, told: 2 })).toBeNull()
  })
})
