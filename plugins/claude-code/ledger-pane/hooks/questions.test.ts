import { describe, expect, test } from 'claude-code/testing'

import type { Question, QuestionWords } from '../types'
import { answerRequest, questionLine, questionState, questionText, replyWords } from './questions.ts'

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
  bead: null,
  planRow: null,
  toldTo: null,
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
