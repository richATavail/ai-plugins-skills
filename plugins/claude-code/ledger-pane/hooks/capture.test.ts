import { describe, expect, test } from 'claude-code/testing'

import { TOPIC_HEADER, TOPIC_QUESTION, askedQuestions, topicAnswer } from './capture.ts'

describe('questions the dialog put', () => {
  const questions = [
    { question: 'Which store?', options: [{ label: 'SQLite' }, { label: 'JSON' }] },
    { question: 'Which keys?', options: [{ label: 'r' }, { label: 'd' }] },
  ]

  // An answered question is a settled decision; an unanswered one is still
  // waiting on the person and must stay open in the ledger.
  test('answered questions carry their answer, unanswered ones none', () => {
    expect(askedQuestions(questions, { 'Which store?': 'SQLite' })).toEqual([
      { title: 'Which store?', options: ['SQLite', 'JSON'], answer: 'SQLite' },
      { title: 'Which keys?', options: ['r', 'd'], answer: null },
    ])
  })

  // A refused or dismissed dialog has no answers at all.
  test('a dialog with no answers leaves every question open', () => {
    expect(askedQuestions(questions, undefined).map(one => one.answer)).toEqual([null, null])
    expect(askedQuestions(questions, { 'Which store?': '  ' })[0]?.answer).toBeNull()
  })
})

describe('the topic question', () => {
  const topic = { question: TOPIC_QUESTION, header: TOPIC_HEADER, options: [{ label: 'Parser' }, { label: 'No topic for now' }] }
  const other = { question: 'Which store?', header: 'Store', options: [{ label: 'SQLite' }, { label: 'JSON' }] }

  // The plugin, not Claude, acts on this answer, so a topic picked or
  // typed must come through as its name, and every way of not choosing
  // must leave the session unsorted.
  test('a topic picked or typed is named; declining, dismissing or idling is none', () => {
    expect(topicAnswer([topic], { [TOPIC_QUESTION]: 'Parser' }, false)).toBe('Parser')
    expect(topicAnswer([topic], { [TOPIC_QUESTION]: '  New work  ' }, false)).toBe('New work')
    expect(topicAnswer([topic], { [TOPIC_QUESTION]: 'No topic for now' }, false)).toBeNull()
    expect(topicAnswer([topic], { [TOPIC_QUESTION]: "I'll choose in /ledger" }, false)).toBeNull()
    expect(topicAnswer([topic], undefined, false)).toBeNull()
    expect(topicAnswer([topic], { [TOPIC_QUESTION]: 'Parser' }, true)).toBeNull()
  })

  // Only the exact question counts: a question that merely looks like it,
  // or a call without it, is an ordinary decision.
  test('other questions are not the topic question', () => {
    expect(topicAnswer([other], { 'Which store?': 'SQLite' }, false)).toBeUndefined()
    expect(topicAnswer([{ ...topic, header: 'Area' }], { [TOPIC_QUESTION]: 'Parser' }, false)).toBeUndefined()
  })

  // The topic question is acted on, never recorded as a decision, while the
  // questions beside it are recorded as usual.
  test('the topic question is not recorded as a decision', () => {
    expect(askedQuestions([topic, other], { [TOPIC_QUESTION]: 'Parser', 'Which store?': 'SQLite' }).map(one => one.title)).toEqual([
      'Which store?',
    ])
  })
})
