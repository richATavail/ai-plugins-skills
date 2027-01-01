import { describe, expect, test } from 'claude-code/testing'

import { TOPIC_HEADER, TOPIC_QUESTION, askedQuestions, isMalformed, topicAnswer } from './capture.ts'

describe('questions the dialog put', () => {
  const questions = [
    { question: 'Which store?', options: [{ label: 'SQLite' }, { label: 'JSON' }] },
    { question: 'Which keys?', options: [{ label: 'r' }, { label: 'd' }] },
  ]

  // An answered question is a settled decision; an unanswered one is still
  // waiting on the person and must stay open in the ledger.
  test('answered questions carry their answer, unanswered ones none', () => {
    expect(askedQuestions(questions, { answers: { 'Which store?': 'SQLite' } })).toEqual([
      { title: 'Which store?', options: ['SQLite', 'JSON'], answer: 'SQLite', said: null },
      { title: 'Which keys?', options: ['r', 'd'], answer: null, said: null },
    ])
  })

  // A refused or dismissed dialog has no answers at all.
  test('a dialog with no answers leaves every question open', () => {
    expect(askedQuestions(questions, undefined).map(one => one.answer)).toEqual([null, null])
    expect(askedQuestions(questions, { answers: { 'Which store?': '  ' } })[0]?.answer).toBeNull()
  })

  // Written in place of picking, they are on the whole dialog and may ask
  // something back: they decide nothing, and go where an answer is missing.
  test('words of their own stand with what was left unanswered', () => {
    const asked = askedQuestions(questions, { answers: { 'Which store?': 'SQLite' }, response: ' The keys can wait. ' })
    expect(asked.map(({ answer, said }) => [answer, said])).toEqual([['SQLite', null], [null, 'The keys can wait.']])
    expect(askedQuestions(questions, { answers: {}, response: 'Why ask?' }).map(({ answer, said }) => [answer, said])).toEqual([[null, 'Why ask?'], [null, 'Why ask?']])
    expect(askedQuestions(questions, { answers: {}, response: ' \n' }).map(one => one.said)).toEqual([null, null])
  })

  // With every question answered, no open one is there to hold them.
  test('words beside answers to all go with each answer', () => {
    const asked = askedQuestions(questions, { answers: { 'Which store?': 'SQLite', 'Which keys?': 'r' }, response: 'For now.' })
    expect(asked.map(({ answer, said }) => [answer, said])).toEqual([['SQLite (also wrote: For now.)', null], ['r (also wrote: For now.)', null]])
  })

  // The words may be about the topic question, and nobody can know, so they are
  // put with a decision, answered or not, only where that one was answered.
  test('words beside an unanswered topic question go with no decision', () => {
    const topic = { question: TOPIC_QUESTION, header: TOPIC_HEADER, options: [] }
    const put = [topic, { question: 'Which store?', options: [] }]
    const said = (answers: Record<string, string>) => askedQuestions(put, { answers, response: 'Put it under Parser' }).map(one => [one.answer, one.said])
    expect(said({ 'Which store?': 'SQLite' })).toEqual([['SQLite', null]])
    expect(said({ 'Which store?': 'SQLite', [TOPIC_QUESTION]: ' ' })).toEqual([['SQLite', null]])
    expect(said({ 'Which store?': 'SQLite', [TOPIC_QUESTION]: 'Parser' })).toEqual([['SQLite (also wrote: Put it under Parser)', null]])
    expect(said({})).toEqual([[null, null]])
    expect(said({ [TOPIC_QUESTION]: 'Parser' })).toEqual([[null, 'Put it under Parser']])
    expect(askedQuestions([topic], { answers: {}, response: 'Parser work' })).toEqual([])
    // A note is on its own question, so it stays whatever became of the topic.
    const annotations = { 'Which store?': { notes: 'ask Ops' } }
    expect(askedQuestions(put, { answers: {}, response: 'Parser work', annotations })[0]?.said).toBe('ask Ops')
  })

  // A note is on one question, so it needs no guess: it goes with that one only.
  test('a note goes with the question it was written beside', () => {
    const annotations = { 'Which store?': { notes: ' only until March ', preview: 'a table' } }
    const said = (dialog: object) => askedQuestions(questions, { annotations, ...dialog }).map(one => [one.answer, one.said])
    expect(said({ answers: { 'Which store?': 'SQLite', 'Which keys?': 'r' } })).toEqual([['SQLite (also wrote: only until March)', null], ['r', null]])
    expect(said({ answers: { 'Which store?': 'SQLite' } })).toEqual([['SQLite (also wrote: only until March)', null], [null, null]])
    expect(said({ answers: { 'Which keys?': 'r' } })).toEqual([[null, 'only until March'], ['r', null]])
    // With words on the whole dialog too, both are there and can be told apart.
    expect(said({ answers: { 'Which store?': 'SQLite', 'Which keys?': 'r' }, response: 'For now.' })).toEqual([
      ['SQLite (also wrote: only until March) (also wrote: For now.)', null],
      ['r (also wrote: For now.)', null],
    ])
    expect(said({ answers: {}, response: 'For now.' })).toEqual([[null, 'only until March\nFor now.'], [null, 'For now.']])
  })

  // The tool's types say nothing of what an annotation holds.
  test('an annotation without words is no note', () => {
    for (const one of [undefined, null, 'notes', {}, { notes: ' ' }, { notes: 3 }, { preview: 'a table' }]) {
      const asked = askedQuestions(questions, { answers: { 'Which store?': 'SQLite' }, annotations: { 'Which store?': one, 'Which keys?': one } })
      expect(asked.map(({ answer, said }) => [answer, said])).toEqual([['SQLite', null], [null, null]])
    }
  })

  // The person went away, and may not have been done: what stood there was
  // never sent, so it is nobody's.
  test('of a dialog that ran out of time no words are read', () => {
    const left = { response: 'yes but only if', annotations: { 'Which store?': { notes: 'until' }, 'Which keys?': { notes: 'until' } }, afkTimeoutMs: 60_000 }
    for (const answers of [{}, { 'Which store?': 'SQLite' }, { 'Which store?': 'SQLite', 'Which keys?': 'r' }]) {
      expect(askedQuestions(questions, { ...left, answers })).toEqual(askedQuestions(questions, { answers }))
    }
  })
})

describe('a call that Claude Code refuses as malformed', () => {
  // As Claude Code 2.1.358 gives them. Only the first shows no dialog; of the
  // others the person saw one, or nobody can tell.
  for (const [what, outcome, is] of [
    ['malformed', { isError: true, result: 'InputValidationError: [\n  {\n    "code": "unrecognized_keys"' }, true],
    ['left with Esc', { isError: true, result: "Error: The user doesn't want to proceed with this tool use. The tool use was rejected" }, false],
    ['declined in a program of its own', { isError: true, result: 'Error: User declined' }, false],
    ['failed with nothing stored', { isError: true, result: undefined }, false],
    ['answered', { result: { questions: [], answers: {} } }, false],
    ['answered with those very words', { result: 'InputValidationError: none' }, false],
    ['refused by a hook', { deny: 'InputValidationError: no' }, false],
  ] as const) {
    test(`is told from one ${what}`, () => {
      expect(isMalformed(outcome)).toBe(is)
    })
  }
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
    expect(askedQuestions([topic, other], { answers: { [TOPIC_QUESTION]: 'Parser', 'Which store?': 'SQLite' } })).toEqual([
      { title: 'Which store?', options: ['SQLite', 'JSON'], answer: 'SQLite', said: null },
    ])
  })
})
