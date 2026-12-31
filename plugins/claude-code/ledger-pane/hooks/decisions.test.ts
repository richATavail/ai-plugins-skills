import { describe, expect, test } from 'claude-code/testing'

import type { DecisionItem, LedgerSession, Topic } from '../types'
import { decisionsIn, decisionsText, isByNumber, typedAnswers, typedNote } from './decisions.ts'
import type { Taken } from './decisions.ts'
import type { Ledger } from './store.ts'

const HERE = '/work/here'
const AT = '2026-10-22T12:00:00.000Z'
const CURRENT = { project: HERE, session: 'S-0001' }

/** An open decision of this chat's ledger session. */
const decision = (id: string, overrides: Partial<DecisionItem> = {}): DecisionItem => ({
  project: HERE,
  tracker: '',
  id,
  ledgerSession: 'S-0001',
  kind: 'decision',
  title: `Which way for ${id}?`,
  status: 'open',
  options: ['Up', 'Down'],
  resolution: null,
  promotedTo: null,
  answer: null,
  held: null,
  editedAt: null,
  source: 'tool',
  sessionId: 's1',
  createdAt: AT,
  updatedAt: AT,
  settledAt: null,
  ...overrides,
})

/** A ledger session of this project. */
const session = (id: string, topic: string | null): LedgerSession => ({
  project: HERE,
  id,
  topic,
  name: id,
  nameSource: 'date',
  topicAskedAt: null,
  firstPrompt: null,
  createdAt: AT,
  updatedAt: AT,
})

const PARSER: Topic = { project: HERE, id: 'T-0001', name: 'Parser', archivedAt: null, createdAt: AT, updatedAt: AT }

/** This chat and another in the topic Parser, and one in no topic. */
const ledger = (...items: DecisionItem[]): Ledger => ({
  items,
  questions: [],
  topics: [PARSER],
  sessions: [session('S-0001', 'T-0001'), session('S-0002', 'T-0001'), session('S-0003', null)],
  batch: { isOn: false, held: [] } as unknown as Ledger['batch'],
})

describe('what is typed after /ledger', () => {
  test('it lists only for decisions, and all of them for all', () => {
    expect(['decisions', ' Decisions ', 'decision', 'decisions all'].map(decisionsIn)).toEqual(['topic', 'topic', 'topic', 'project'])
    expect(['', 'on', 'off', 'all', 'decisions some', 'decisions all now'].map(decisionsIn)).toEqual([null, null, null, null, null, null])
  })
})

describe('the list', () => {
  test('it has the topic’s open ones with their options, and counts the others', () => {
    const { text, shown } = decisionsText(
      ledger(
        decision('D-AAAA', { title: 'Which [store](docs/a.md:4)\nis it?' }),
        decision('D-BBBB', { ledgerSession: 'S-0002', options: [] }),
        decision('D-CCCC', { ledgerSession: 'S-0003' }),
        decision('D-DDDD', { status: 'resolved', settledAt: AT }),
        decision('D-EEEE', { project: '/work/there' }),
      ),
      CURRENT,
      'topic',
    )
    expect(text).toBe(
      [
        '**2 decisions wait for you** in "Parser"',
        '**D-AAAA** · Which store is it?',
        '1. Up\n2. Down',
        '```\nD-AAAA: 1\n```',
        '**D-BBBB** · Which way for D-BBBB?',
        '```\nD-BBBB: your answer\n```',
        'To answer, copy the line under it and send it, with the number of the option you want, or with your own words after the colon.',
        '1 decision waits elsewhere in this project: /ledger decisions all',
      ].join('\n\n'),
    )
    expect(shown.map(({ id }) => id)).toEqual(['D-AAAA', 'D-BBBB'])
  })

  test('signs in a title stay as they were written, also where Markdown is drawn', () => {
    const { text } = decisionsText(ledger(decision('D-AAAA', { title: 'Is <main> of a_b.* or `<nav_x>`?' })), CURRENT, 'topic')
    expect(text).toContain('Is \\<main> of a\\_b.\\* or `<nav_x>`?')
  })

  test('it has the whole project’s when asked', () => {
    const { text } = decisionsText(ledger(decision('D-AAAA'), decision('D-CCCC', { ledgerSession: 'S-0003' })), CURRENT, 'project')
    expect(text).toContain('**2 decisions wait for you** in this project')
    expect(text).toContain('D-CCCC: 1')
    expect(text).not.toContain('elsewhere')
  })

  test('a chat in no topic has its own alone', () => {
    const { text } = decisionsText(ledger(decision('D-AAAA'), decision('D-CCCC', { ledgerSession: 'S-0003' })), { project: HERE, session: 'S-0003' }, 'topic')
    expect(text).toContain('in this chat')
    expect(text).not.toContain('D-AAAA')
  })

  test('one that was answered comes last, with what was said, and waits for nobody’s answer', () => {
    const given = decision('D-AAAA', { answer: { kind: 'option', option: 'Down', at: AT } as DecisionItem['answer'] })
    const { text } = decisionsText(ledger(given, decision('D-BBBB')), CURRENT, 'topic')
    expect(text).toContain('**1 decision waits for you**')
    expect(text.indexOf('D-BBBB')).toBeLessThan(text.indexOf('D-AAAA'))
    expect(text).toContain('You answered: Down. It is not settled yet.')
    expect(text).not.toContain('D-AAAA: 1')
    expect(decisionsText(ledger(given), CURRENT, 'topic').text).toContain('**No decision waits for you** in "Parser"')
  })

  test('one that is held with a batch is not asked for again', () => {
    const held = decision('D-AAAA', { held: { kind: 'option', option: 'Up', at: AT, stands: true } as DecisionItem['held'] })
    const { text } = decisionsText(ledger(held), CURRENT, 'topic')
    expect(text).toContain('You answered: Up. It is held with your batch, and not sent yet.')
    expect(text).not.toContain('D-AAAA: 1')
  })

  test('it says so when there is none, and where there are others', () => {
    expect(decisionsText(ledger(), CURRENT, 'topic').text).toBe('No decision waits for you in "Parser".')
    expect(decisionsText(ledger(decision('D-CCCC', { ledgerSession: 'S-0003' })), CURRENT, 'topic').text).toContain('1 decision waits elsewhere')
  })
})

describe('an answer that is typed', () => {
  const items = [decision('D-AAAA'), decision('D-BBBB', { options: [] }), decision('D-DDDD', { status: 'resolved', settledAt: AT })]
  /** What Claude is told of the answers in this prompt, once that became of them. */
  const note = (prompt: string, taken: Taken = 'recorded', from: readonly DecisionItem[] = items) =>
    typedNote(typedAnswers(prompt, from, HERE).map(one => ({ ...one, taken })))
  const read = (prompt: string) => typedAnswers(prompt, items, HERE).map(({ item, said }) => [item.id, said.kind === 'option' ? said.option : `"${said.text}"`])

  test('a number is the option at that place, and all else is their own words', () => {
    expect(read('D-AAAA: 2')).toEqual([['D-AAAA', 'Down']])
    expect(read(' d-aaaa : 1. ')).toEqual([['D-AAAA', 'Up']])
    expect(read('D-AAAA: 3')).toEqual([['D-AAAA', '"3"']])
    expect(read('D-AAAA: 0')).toEqual([['D-AAAA', '"0"']])
    expect(read('D-AAAA: 2 but later')).toEqual([['D-AAAA', '"2 but later"']])
    expect(read('D-BBBB: 1')).toEqual([['D-BBBB', '"1"']])
  })

  test('a number alone on its line is the option, whatever is said below it', () => {
    expect(read('D-AAAA: 2\n\nThen run the tests.')).toEqual([['D-AAAA', 'Down']])
    expect(read('D-AAAA: 2 \r\nThen run the tests.')).toEqual([['D-AAAA', 'Down']])
    expect(read('D-BBBB: Neither.\nD-AAAA: 1\nThanks')).toEqual([
      ['D-BBBB', '"Neither."'],
      ['D-AAAA', 'Up'],
    ])
  })

  test('several may be answered at once, each with further lines of its own', () => {
    expect(read('D-AAAA: 1\nD-BBBB: Neither.\nSee the design.')).toEqual([
      ['D-AAAA', 'Up'],
      ['D-BBBB', '"Neither.\nSee the design."'],
    ])
  })

  test('a message that only speaks of one is no answer, nor is one to what is not open', () => {
    expect(read('What of D-AAAA: 1?')).toEqual([])
    expect(read('D-AAAA is odd')).toEqual([])
    expect(read('D-AAAA:')).toEqual([])
    expect(read('D-DDDD: 1')).toEqual([])
    expect(read('D-ZZZZ: 1')).toEqual([])
    expect(typedAnswers('D-AAAA: 1', items, '/work/there')).toEqual([])
  })

  test('Claude is told what a number means, and nothing of plain words', () => {
    expect(note('D-AAAA: 2')).toBe('From the ledger, on the answers in this message:\nD-AAAA "Which way for D-AAAA?": they chose "Down".')
    expect(note('D-BBBB: Neither')).toBeNull()
    expect(typedNote([])).toBeNull()
  })

  test('of words that begin with a number, Claude is told which option has it', () => {
    expect(note('D-AAAA: 2 but later')).toContain('the option of that number is "Down"')
    for (const other of ['3 but later', '2.5 seconds', '1-2 days', '2nd one', '12 of them', 'Neither 2']) expect(note(`D-AAAA: ${other}`)).toBeNull()
  })

  test('an answer goes by a number also where words follow it', () => {
    const byNumber = (prompt: string) => typedAnswers(prompt, items, HERE).map(({ said }) => isByNumber(said))
    expect(byNumber('D-AAAA: 2')).toEqual([true])
    expect(byNumber('D-AAAA: 2 but later')).toEqual([true])
    for (const other of ['9', 'option 2', '#2', '2nd one', '1,2', '1-2']) expect(byNumber(`D-AAAA: ${other}`)).toEqual([true])
    expect(byNumber('D-AAAA: Neither')).toEqual([false])
  })

  test('one that could not be written is told with what they answered', () => {
    expect(note('D-AAAA: 2', 'failed')).toContain('could not be recorded. What they answered: "Down"')
    expect(note('D-BBBB: Neither', 'failed')).toContain('"Neither"')
  })

  test('one that the ledger did not take is never told as chosen', () => {
    expect(note('D-AAAA: 2', 'refused')).toContain('not recorded')
    expect(note('D-AAAA: 2', 'refused')).not.toContain('they chose')
  })

  test('one that was reworded since is asked again, and one of another agent is left to that', () => {
    expect(note('D-AAAA: 2', 'reworded')).toContain('Its options now: 1 is "Up", 2 is "Down". If you showed them these since')
    const other = [decision('D-AAAA', { sessionId: 'mcp:zed' })]
    expect(note('D-AAAA: 2', 'recorded', other)).toContain('leave it open')
    const reworded = typedAnswers('D-AAAA: 2', items, HERE).map(one => ({ ...one, taken: 'reworded' as const }))
    expect(typedNote(reworded, true)).toContain('Ask them again, unless you showed them these before that turn.')
    expect(note('D-AAAA: 2', 'reworded', other)).toContain('have them type /ledger decisions')
  })
})
