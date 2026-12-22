import { describe, expect, test } from 'claude-code/testing'

import type { BeadItem, DecisionItem, LedgerSession, Topic } from '../types'
import { QUERY_SCHEMA, decisionAnswer, queryAnswer, queryRequest } from './query'
import type { ListQuery } from './query'
import type { Ledger } from './store'

const HERE = '/work/here'
const THERE = '/work/there'
// October 22 where the test runs: the answers print the reader's local day,
// so a time fixed in UTC would be another day in some time zones.
const AT = new Date(2026, 9, 22, 12).toISOString()

/** A ledger session of this project, in no topic unless a test says so. */
const session = (id: string, overrides: Partial<LedgerSession> = {}): LedgerSession => ({
  project: HERE,
  id,
  topic: null,
  name: `Session ${id}`,
  nameSource: 'date',
  topicAskedAt: null,
  firstPrompt: null,
  createdAt: AT,
  updatedAt: AT,
  ...overrides,
})

/** An active topic of this project. */
const topic = (id: string, name: string, overrides: Partial<Topic> = {}): Topic => ({
  project: HERE,
  id,
  name,
  archivedAt: null,
  createdAt: AT,
  updatedAt: AT,
  ...overrides,
})

/** An open decision raised in the current session. */
const decision = (id: string, overrides: Partial<DecisionItem> = {}): DecisionItem => ({
  project: HERE,
  id,
  ledgerSession: 'S-0001',
  kind: 'decision',
  title: `Decision ${id}`,
  status: 'open',
  options: [],
  resolution: null,
  promotedTo: null,
  answer: null,
  editedAt: null,
  source: 'tool',
  sessionId: 's1',
  createdAt: AT,
  updatedAt: AT,
  settledAt: null,
  ...overrides,
})

/** An open bead captured in the current session. */
const bead = (id: string, overrides: Partial<BeadItem> = {}): BeadItem => ({
  project: HERE,
  id,
  ledgerSession: 'S-0001',
  kind: 'bead',
  title: `Bead ${id}`,
  status: 'open',
  source: 'shell',
  sessionId: 's1',
  createdAt: AT,
  updatedAt: AT,
  settledAt: null,
  ...overrides,
})

/**
 * Two sessions share the topic Parser, one is in no topic and one in an
 * archived topic. Another project has a topic of the same name and
 * sessions of the same IDs, since both are unique only within a project,
 * and holds them first, so one taken without regard to project is wrong.
 */
const LEDGER: Ledger = {
  topics: [topic('T-2', 'Old', { archivedAt: AT }), topic('T-9', 'Parser', { project: THERE }), topic('T-1', 'Parser')],
  sessions: [
    session('S-0001', { topic: 'T-9', project: THERE, name: 'Elsewhere' }),
    session('S-0002', { topic: 'T-9', project: THERE, name: 'Elsewhere' }),
    session('S-0001', { topic: 'T-1' }),
    session('S-0002', { topic: 'T-1' }),
    session('S-0003'),
    session('S-0004', { topic: 'T-2' }),
  ],
  items: [
    bead('there-a', { project: THERE }),
    bead('ws-a', { status: 'in_progress' }),
    decision('D-AAAA', { options: ['a', 'b'] }),
    bead('ws-b', { status: 'closed', ledgerSession: 'S-0002', settledAt: '2026-10-23T00:00:00Z' }),
    bead('ws-c', { status: 'gone', settledAt: '2026-10-24T00:00:00Z' }),
    decision('D-BBBB', { status: 'resolved', options: ['x'], resolution: 'use\nSQLite', settledAt: '2026-10-22T00:00:00Z' }),
    bead('ws-d', { ledgerSession: 'S-0003' }),
    bead('ws-e', { ledgerSession: 'S-0004' }),
  ],
}

const CURRENT = { project: HERE, session: 'S-0001' }

/** The list asked for by default. */
const DEFAULTS: ListQuery = { kind: 'all', status: 'open', scope: 'topic', topic: null, limit: 50 }

/** The answer's lines to a query that varies from the defaults by `overrides`. */
const lines = (overrides: Partial<ListQuery> = {}, current = CURRENT, ledger = LEDGER): string[] => {
  const answer = queryAnswer(ledger, current, { ...DEFAULTS, ...overrides }, null)
  if ('refusal' in answer) throw new Error(answer.refusal)
  return answer.text.split('\n')
}

/** The IDs an answer lists, in order: the first word of each line after the heading. */
const ids = (...query: Parameters<typeof lines>): (string | undefined)[] =>
  lines(...query)
    .slice(1)
    .map(line => line.split(' ')[0])

describe('checking a query', () => {
  // Called with nothing, the tool answers what an agent most often wants:
  // everything still open in its topic.
  test('every input has a default', () => {
    expect(queryRequest({})).toEqual(DEFAULTS)
    expect(queryRequest({ kind: 'bead', status: 'all', topic: ' Parser ' })).toEqual({
      kind: 'bead',
      status: 'all',
      scope: 'topic',
      topic: 'Parser',
      limit: 50,
    })
  })

  // A mistaken value must not quietly become the default: the agent would
  // take the answer for what it asked. The refusal names what is allowed.
  test('a value not offered is refused', () => {
    expect(queryRequest({ kind: 'epic' })).toEqual({ refusal: 'kind must be one of bead, decision, all.' })
    expect(queryRequest({ status: 5 })).toEqual({ refusal: 'status must be one of open, closed, all.' })
    expect(queryRequest({ scope: 'all' })).toEqual({ refusal: 'scope must be one of session, topic, project.' })
    expect(queryRequest({ topic: '' })).toEqual({ refusal: 'topic must be a topic name or ID.' })
    for (const limit of [0, 2.5, '10']) {
      expect(queryRequest({ limit })).toEqual({ refusal: 'limit must be a whole number, 1 or more.' })
    }
    expect(queryRequest({ id: ' ' })).toEqual({ refusal: 'id must be a decision ID.' })
  })

  // A lookup by ID has nothing to filter; taking the filters without a
  // word would let Claude think they applied.
  test('an ID goes alone', () => {
    expect(queryRequest({ id: ' D-AAAA ' })).toEqual({ id: 'D-AAAA' })
    expect(queryRequest({ id: 'D-AAAA', status: 'all' })).toEqual({ refusal: 'id goes alone, without status.' })
  })

  // A named topic and another scope ask for two different things.
  test('a topic with another scope is refused', () => {
    expect(queryRequest({ topic: 'Parser', scope: 'project' })).toEqual({ refusal: 'topic goes only with scope "topic".' })
    expect(queryRequest({ topic: 'Parser', scope: 'topic' })).toMatchObject({ topic: 'Parser' })
  })

  // Claude calls it with no input at all only if the schema lets it.
  test('the schema requires nothing', () => {
    expect('required' in QUERY_SCHEMA).toBe(false)
  })
})

describe('answering a query', () => {
  // The whole form: open before closed, decisions before beads, the last
  // closed first, another session named. It is an index: options and
  // outcomes stay out, being what makes a large topic's answer large.
  test('both kinds, open and closed', () => {
    expect(lines({ status: 'all' })).toEqual([
      'Topic "Parser": 2 open, 3 closed',
      'D-AAAA  decision  open  Decision D-AAAA',
      'ws-a  bead  in_progress  Bead ws-a',
      'D-BBBB  decision  resolved  Decision D-BBBB',
      'ws-c  bead  gone  Bead ws-c',
      'ws-b  bead  closed  Bead ws-b [S-0002]',
    ])
  })

  // Closed items pile up for as long as they are kept, so only the last
  // closed are listed, whichever kind they are, and the heading says some
  // are missing. Open ones are what is left to do and are never cut.
  test('the limit cuts closed items only, and says so', () => {
    expect(lines({ status: 'all', limit: 2 })).toEqual([
      'Topic "Parser": 2 open, 3 closed (the last 2 closed shown; limit sets how many)',
      'D-AAAA  decision  open  Decision D-AAAA',
      'ws-a  bead  in_progress  Bead ws-a',
      'ws-c  bead  gone  Bead ws-c',
      'ws-b  bead  closed  Bead ws-b [S-0002]',
    ])
    expect(lines({ limit: 1 })[0]).toBe('Topic "Parser": 2 open')
    expect(ids({ limit: 1 })).toEqual(['D-AAAA', 'ws-a'])
  })

  // An answer given in the pane leaves the decision open until Claude
  // settles it. Without it on the line, an agent reading the ledger after
  // compaction would ask again. A long reply is cut; the ID gives it whole.
  test('an answer waiting to be settled is shown', () => {
    const answered: Ledger = {
      ...LEDGER,
      items: [
        decision('D-AAAA', { answer: { kind: 'option', option: 'SQLite', at: AT } }),
        decision('D-CCCC', { answer: { kind: 'reply', text: 'x'.repeat(200), at: AT } }),
      ],
    }
    expect(lines({}, CURRENT, answered).slice(1)).toEqual([
      'D-AAAA  decision  open  Decision D-AAAA (answered in the pane: SQLite; not yet settled)',
      `D-CCCC  decision  open  Decision D-CCCC (answered in the pane: ${'x'.repeat(79)}…; not yet settled)`,
    ])
  })

  // The heading counts only what was asked for, so a count is never read
  // as covering statuses the query left out.
  test('one status', () => {
    expect(lines()[0]).toBe('Topic "Parser": 2 open')
    expect(ids()).toEqual(['D-AAAA', 'ws-a'])
    expect(lines({ status: 'closed' })[0]).toBe('Topic "Parser": 3 closed')
    expect(ids({ status: 'closed' })).toEqual(['D-BBBB', 'ws-c', 'ws-b'])
  })

  // The heading says one kind was asked for, for the same reason.
  test('one kind', () => {
    expect(lines({ kind: 'bead' })).toEqual(['Topic "Parser" (beads only): 1 open', 'ws-a  bead  in_progress  Bead ws-a'])
    expect(lines({ kind: 'decision' })[0]).toBe('Topic "Parser" (decisions only): 1 open')
    expect(ids({ kind: 'decision' })).toEqual(['D-AAAA'])
  })

  // An agent knows a topic by the name the person uses, in any case, or by
  // the ID a note gave it; an archived topic is still on record.
  test('a topic by name or ID, archived or not', () => {
    expect(lines({ topic: 'pARSER' })).toEqual(lines())
    expect(lines({ topic: 'T-1' })).toEqual(lines())
    expect(lines({ topic: 'Old' })).toEqual(['Topic "Old": 1 open', 'ws-e  bead  open  Bead ws-e [S-0004]'])
  })

  // A topic's ID in another project names nothing in this one.
  test('another project’s topic is not found', () => {
    expect(() => lines({ topic: 'T-9' })).toThrow('No topic "T-9" in this project.')
  })

  // Every text a person or agent wrote can hold a line break, and a second
  // line would read as another item.
  test('an item is one line whatever its texts hold', () => {
    const broken: Ledger = {
      topics: [],
      sessions: [session('S-0001')],
      items: [decision('D-AAAA', { title: 'Which\nstore?', answer: { kind: 'reply', text: 'a\r\nb', at: AT } })],
    }
    expect(lines({ scope: 'project' }, CURRENT, broken)).toEqual([
      'This project: 1 open',
      'D-AAAA  decision  open  Which store? (answered in the pane: a b; not yet settled)',
    ])
  })

  // An empty answer to a misspelled topic would read as nothing being
  // open; the refusal offers the names to choose from.
  test('an unknown topic is refused, naming the active ones', () => {
    const named = (ledger: Ledger) =>
      queryAnswer(ledger, CURRENT, { ...DEFAULTS, topic: 'Nope' }, null)
    expect(named(LEDGER)).toEqual({ refusal: 'No topic "Nope" in this project. Its topics: Parser.' })
    expect(named({ ...LEDGER, topics: [] })).toEqual({ refusal: 'No topic "Nope" in this project. It has no active topics.' })
  })

  // The project scope is this project's alone, though another's rows are
  // in the same database.
  test('the session and project scopes', () => {
    expect(lines({ scope: 'session', status: 'all' })[0]).toBe('This session: 2 open, 2 closed')
    expect(ids({ scope: 'session', status: 'all' })).toEqual(['D-AAAA', 'ws-a', 'D-BBBB', 'ws-c'])
    expect(lines({ scope: 'project' })[0]).toBe('This project: 4 open')
    expect(ids({ scope: 'project' })).toEqual(['D-AAAA', 'ws-a', 'ws-d', 'ws-e'])
  })

  // A session in no topic has none to answer for; the heading says so,
  // rather than letting it pass for a topic's answer.
  test('a session in no topic answers for itself', () => {
    expect(lines({}, { project: HERE, session: 'S-0003' })).toEqual([
      'This session (in no topic): 1 open',
      'ws-d  bead  open  Bead ws-d',
    ])
    expect(lines({}, CURRENT, { items: [], topics: [], sessions: [session('S-0001')] })).toEqual([
      'This session (in no topic): 0 open',
    ])
  })

  // Statuses from the cache must not pass for what bd says now.
  test('stale beads are warned of', () => {
    const answer = queryAnswer(LEDGER, CURRENT, DEFAULTS, 'timed out')
    expect('text' in answer && answer.text.split('\n').at(-1)).toBe('Warning: bead statuses may be stale: timed out')
  })
})

describe('looking a decision up', () => {
  /** The lines of the answer to a lookup of `id` among `items`. */
  const found = (id: string, items: Ledger['items']): string[] => {
    const answer = decisionAnswer({ ...LEDGER, items }, CURRENT, id)
    if ('refusal' in answer) throw new Error(answer.refusal)
    return answer.text.split('\n')
  }

  // The list leaves out what this must give: every option as offered, and
  // the whole answer the person is waiting for Claude to act on.
  test('an open decision, with its options and the answer awaiting it', () => {
    const item = decision('D-AAAA', { options: ['SQLite; WAL', 'JSON'], answer: { kind: 'reply', text: 'Both,\nfor now', at: AT } })
    expect(found('D-AAAA', [item])).toEqual([
      'D-AAAA  decision  open  Decision D-AAAA',
      'Options:',
      '- SQLite; WAL',
      '- JSON',
      'Answered in the pane, Oct 22, not yet settled: Both,',
      'for now',
      'Raised in S-0001 "Session S-0001", Oct 22',
    ])
  })

  // A settled one says how it ended, and where it went.
  test('a settled decision, with its outcome', () => {
    const item = decision('D-BBBB', { status: 'resolved', resolution: 'SQLite', editedAt: AT, promotedTo: 'ws-k2' })
    expect(found('D-BBBB', [item])).toEqual([
      'D-BBBB  decision  resolved  Decision D-BBBB',
      'Resolved: SQLite',
      'Raised in S-0001 "Session S-0001", Oct 22',
      'Edited by Claude, Oct 22',
      'Promoted to ws-k2',
    ])
    expect(found('D-CCCC', [decision('D-CCCC', { status: 'dropped' })])[1]).toBe('Dropped')
  })

  // The ledger holds only a bead's title and status, so the refusal says
  // where the rest is. Another project's item is as unknown as none.
  test('a bead is left to bd, and an unknown ID refused', () => {
    expect(decisionAnswer(LEDGER, CURRENT, 'ws-a')).toEqual({ refusal: 'ws-a is a bead; run bd show ws-a.' })
    expect(decisionAnswer(LEDGER, CURRENT, 'D-ZZZZ')).toEqual({ refusal: 'No decision D-ZZZZ in this project.' })
    expect(decisionAnswer(LEDGER, CURRENT, 'there-a')).toEqual({ refusal: 'No decision there-a in this project.' })
  })
})
