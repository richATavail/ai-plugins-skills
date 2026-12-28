import { describe, expect, test } from 'claude-code/testing'

import type { DecisionItem, LedgerSession, RowKey, TicketItem, TierPath, Topic } from '../types'
import type { Ledger } from './store.ts'
import { breadcrumb, clearQuestion, clearSummary, countsOf, heldBeneath, homePath, isLive, isSameRow, moveTarget, parentPath, pathOf, recentTopics, tierView } from './tiers.ts'
import type { ViewLine, ViewOptions } from './tiers.ts'

const HERE = '/work/here'
const THERE = '/work/there'
const AT = '2026-10-22T00:00:00Z'

/** A decision in ledger session `session` of HERE; tests override what they vary. */
const decision = (id: string, session: string, overrides: Partial<DecisionItem> = {}): DecisionItem => ({
  project: HERE,
  tracker: '',
  id,
  ledgerSession: session,
  kind: 'decision',
  title: id,
  status: 'open',
  options: [],
  resolution: null,
  promotedTo: null,
  answer: null,
  held: null,
  editedAt: null,
  source: 'tool',
  sessionId: 'c1',
  createdAt: AT,
  updatedAt: AT,
  settledAt: null,
  ...overrides,
})

/** A bead in ledger session `session` of HERE; tests override what they vary. */
const bead = (id: string, session: string, overrides: Partial<TicketItem> = {}): TicketItem => ({
  project: HERE,
  tracker: 'bd',
  id,
  ledgerSession: session,
  kind: 'ticket',
  title: id,
  status: 'open',
  source: 'shell',
  sessionId: 'c1',
  createdAt: AT,
  updatedAt: AT,
  url: null,
  settledAt: null,
  reportedAt: AT,
  checkedAt: null,
  ...overrides,
})

/** A ledger session of HERE in `topic` (null for Unsorted). */
const session = (id: string, topic: string | null, overrides: Partial<LedgerSession> = {}): LedgerSession => ({
  project: HERE,
  id,
  topic,
  name: `name ${id}`,
  nameSource: 'prompt',
  topicAskedAt: AT,
  firstPrompt: null,
  createdAt: AT,
  updatedAt: AT,
  ...overrides,
})

/** A topic of HERE. */
const topic = (id: string, name: string, overrides: Partial<Topic> = {}): Topic => ({
  project: HERE,
  id,
  name,
  archivedAt: null,
  createdAt: AT,
  updatedAt: AT,
  ...overrides,
})

/**
 * One project with a topic "Parser" holding a working session (S-1), a
 * finished one (S-2) and an empty one (S-3); an archived topic; an
 * Unsorted session (S-4); and a second project with nothing outstanding.
 */
const LEDGER: Ledger = {
  batch: { isOn: false, held: 0 },
  questions: [],
  // By name, as the store loads them.
  topics: [topic('T-3', 'Lexer'), topic('T-2', 'Old', { archivedAt: AT }), topic('T-1', 'Parser', { updatedAt: '2026-10-23T00:00:00Z' })],
  sessions: [
    session('S-1', 'T-1'),
    session('S-2', 'T-1'),
    session('S-3', 'T-1'),
    session('S-4', null),
    session('S-9', null, { project: THERE }),
  ],
  items: [
    bead('ws-1', 'S-1'),
    decision('D-1', 'S-1'),
    decision('D-2', 'S-1', { status: 'resolved', settledAt: AT }),
    bead('ws-2', 'S-2', { status: 'closed', settledAt: AT }),
    decision('D-4', 'S-4'),
    decision('D-9', 'S-9', { project: THERE, status: 'dropped', settledAt: AT }),
  ],
}

const FOLDED: ViewOptions = { current: null, isShowingSettled: false, isFlat: false }

/** A view's lines as short strings, so a test reads the whole view at once. */
const shape = (lines: readonly ViewLine[]): string[] =>
  lines.map(line => {
    switch (line.line) {
      case 'heading':
        return `# ${line.text}`
      case 'fold':
        return `~ ${line.text}`
      case 'tier':
        return `> ${line.label}${line.counts === '' ? '' : ` [${line.counts}]`}`
      case 'item':
        return `- ${line.item.id}`
    }
  })

describe('answers held in a batch', () => {
  const held = { kind: 'option', option: 'Yes', at: AT, stands: true } as const
  const items = [
    decision('D-1', 'S-1', { held }),
    decision('D-2', 'S-1', { held: { ...held, stands: false } }),
    decision('D-3', 'S-1', { answer: { kind: 'option', option: 'Yes', at: AT } }),
    decision('D-4', 'S-4', { held }),
    decision('D-9', 'S-9', { project: THERE, held }),
  ]
  const ledger: Ledger = { ...LEDGER, items }

  // Left is what still waits on the person: not what they have answered.
  test('a row counts what is held beneath it, and what is left', () => {
    expect(countsOf(items.slice(0, 3))).toEqual({ decisions: 3, tickets: 0, held: 1, left: 1 })
  })

  test('what is held beneath a row is of that place and project alone', () => {
    const ids = (key: RowKey) => heldBeneath(ledger, key).map(({ id }) => id)
    expect(ids({ row: 'project', project: HERE })).toEqual(['D-1', 'D-4'])
    expect(ids({ row: 'topic', project: HERE, topic: 'T-1' })).toEqual(['D-1'])
    expect(ids({ row: 'topic', project: HERE, topic: null })).toEqual(['D-4'])
    expect(ids({ row: 'session', project: HERE, session: 'S-1' })).toEqual(['D-1'])
    expect(ids({ row: 'item', project: HERE, tracker: '', id: 'D-1' })).toEqual([])
  })
})

describe('what each tier shows', () => {
  // The top tier is a list of projects with counts; a project with nothing
  // outstanding is noise until asked for.
  test('all projects: quiet projects fold', () => {
    expect(shape(tierView(LEDGER, { tier: 'all' }, FOLDED))).toEqual([
      '> here [2 ? · 1 ●]',
      '~ 1 project with nothing outstanding; s shows them',
    ])
    expect(shape(tierView(LEDGER, { tier: 'all' }, { ...FOLDED, isShowingSettled: true }))).toEqual([
      '> here [2 ? · 1 ●]',
      '> there',
    ])
  })

  // A project lists its active topics, then Unsorted, each with the counts
  // rolled up from its sessions; archived topics fold.
  test('a project: topics roll up, archived ones fold', () => {
    expect(shape(tierView(LEDGER, { tier: 'project', project: HERE }, FOLDED))).toEqual([
      '> Lexer',
      '> Parser [1 ? · 1 ●]',
      '> Unsorted [1 ?]',
      '~ 1 archived topic; s shows them',
    ])
  })

  // A topic is the roll-up of its sessions: each session heads its own
  // outstanding items. A finished session folds; an empty one is not
  // listed at all.
  test('a topic: sessions head their items; finished fold; empty hidden', () => {
    expect(shape(tierView(LEDGER, { tier: 'topic', project: HERE, topic: 'T-1' }, FOLDED))).toEqual([
      '> S-1 name S-1 [1 ? · 1 ●]',
      '- D-1',
      '- ws-1',
      '~ 1 done item; s shows them',
      '~ 1 finished session; s shows them',
    ])
    expect(shape(tierView(LEDGER, { tier: 'topic', project: HERE, topic: 'T-1' }, { ...FOLDED, isShowingSettled: true }))).toEqual([
      '> S-1 name S-1 [1 ? · 1 ●]',
      '- D-1',
      '- ws-1',
      '- D-2',
      '> S-2 name S-2',
      '- ws-2',
    ])
  })

  // The session this Claude Code session writes to always has a place to
  // look, even before it holds anything or once everything in it is
  // settled.
  test('the current session is listed even when empty', () => {
    const current = { project: HERE, session: 'S-3' }
    expect(shape(tierView(LEDGER, { tier: 'topic', project: HERE, topic: 'T-1' }, { ...FOLDED, current }))).toContain(
      '> S-3 name S-3 ◂ this session',
    )
  })

  // A session lists decisions before beads, then folds what is settled.
  test('a session: its items, settled folded', () => {
    expect(shape(tierView(LEDGER, { tier: 'session', project: HERE, session: 'S-1' }, FOLDED))).toEqual([
      '- D-1',
      '- ws-1',
      '~ 1 done item; s shows them',
    ])
  })

  // Flattened, a project is every outstanding item under its topic, and
  // the top tier names the project in each heading.
  test('flat views group outstanding items by topic and project', () => {
    expect(shape(tierView(LEDGER, { tier: 'project', project: HERE }, { ...FOLDED, isFlat: true }))).toEqual([
      '# Parser',
      '- D-1',
      '- ws-1',
      '# Unsorted',
      '- D-4',
    ])
    expect(shape(tierView(LEDGER, { tier: 'all' }, { ...FOLDED, isFlat: true }))[0]).toBe('# here › Parser')
  })
})

describe('moving between tiers', () => {
  // The pane opens where the session's work is: its topic, or Unsorted.
  test('home is the current session’s topic, or Unsorted', () => {
    expect(homePath(LEDGER, { project: HERE, session: 'S-1' })).toEqual({ tier: 'topic', project: HERE, topic: 'T-1' })
    expect(homePath(LEDGER, { project: HERE, session: 'S-4' })).toEqual({ tier: 'topic', project: HERE, topic: null })
    expect(homePath(LEDGER, null)).toEqual({ tier: 'all' })
  })

  // Up from a session goes to the topic it is in, wherever it was opened from.
  test('up climbs one tier at a time', () => {
    expect(parentPath(LEDGER, { tier: 'session', project: HERE, session: 'S-1' })).toEqual({ tier: 'topic', project: HERE, topic: 'T-1' })
    expect(parentPath(LEDGER, { tier: 'topic', project: HERE, topic: null })).toEqual({ tier: 'project', project: HERE })
    expect(parentPath(LEDGER, { tier: 'project', project: HERE })).toEqual({ tier: 'all' })
    expect(parentPath(LEDGER, { tier: 'all' })).toBeNull()
  })

  // Tier rows drill; item rows do not.
  test('tier rows name the tier they drill into', () => {
    expect(pathOf({ row: 'topic', project: HERE, topic: null })).toEqual({ tier: 'topic', project: HERE, topic: null })
    expect(pathOf({ row: 'item', project: HERE, tracker: '', id: 'D-1' })).toBeNull()
  })

  // A tier cleared or merged away must send the pane home, not leave it
  // showing nothing under a stale name.
  test('a path to a tier that is gone is not live', () => {
    expect(isLive(LEDGER, { tier: 'topic', project: HERE, topic: 'T-1' })).toBe(true)
    expect(isLive(LEDGER, { tier: 'topic', project: HERE, topic: 'T-404' })).toBe(false)
    expect(isLive(LEDGER, { tier: 'session', project: HERE, session: 'S-404' })).toBe(false)
  })

  // The breadcrumb says where the pane is, from the top, ending at the
  // tier shown.
  test('the breadcrumb names every tier above', () => {
    const labels = (path: TierPath): string[] => breadcrumb(LEDGER, path).map(crumb => crumb.label)
    expect(labels({ tier: 'all' })).toEqual(['All'])
    expect(labels({ tier: 'project', project: HERE })).toEqual(['All', 'here'])
    expect(labels({ tier: 'topic', project: HERE, topic: null })).toEqual(['All', 'here', 'Unsorted'])
    expect(labels({ tier: 'session', project: HERE, session: 'S-1' })).toEqual(['All', 'here', 'Parser', 'S-1 name S-1'])
  })

  // A click on a crumb must land on the tier it names, so each crumb's
  // path is that tier, and the last is the tier shown.
  test('each crumb leads to the tier it names', () => {
    const shown: TierPath = { tier: 'topic', project: HERE, topic: null }
    expect(breadcrumb(LEDGER, shown).map(crumb => crumb.path)).toEqual([
      { tier: 'all' },
      { tier: 'project', project: HERE },
      shown,
    ])
  })

  // Inside a session the topic is not in the path, so the topic crumb has
  // to be found from the session: S-1 is filed under Parser (T-1).
  test('a session’s topic crumb leads to the session’s own topic', () => {
    const session: TierPath = { tier: 'session', project: HERE, session: 'S-1' }
    expect(breadcrumb(LEDGER, session).map(crumb => crumb.path)).toEqual([
      { tier: 'all' },
      { tier: 'project', project: HERE },
      { tier: 'topic', project: HERE, topic: 'T-1' },
      session,
    ])
  })
})

describe('the topic question’s offer', () => {
  // The question offers the topics most likely wanted: active ones, most
  // recently used first.
  test('active topics, most recently used first', () => {
    expect(recentTopics(LEDGER, HERE).map(one => one.name)).toEqual(['Parser', 'Lexer'])
  })
})

describe('clearing', () => {
  // The confirmation must count everything that goes, open and settled,
  // so the person knows what they are deleting.
  test('the confirmation counts what a topic holds', () => {
    const summary = clearSummary(LEDGER, { tier: 'topic', project: HERE, topic: 'T-1' })
    expect(summary).toEqual({ name: 'Parser', sessions: 3, decisions: 2, openDecisions: 1, tickets: 2, openTickets: 1, questions: 0, openQuestions: 0 })
    expect(clearQuestion('topic', summary)).toBe(
      'Clear topic "Parser": 3 sessions, 2 decisions (1 open), 2 tickets (1 open)? Tickets in their trackers are untouched.',
    )
    expect(clearSummary(LEDGER, { tier: 'project', project: HERE }).sessions).toBe(4)
  })

  // They are deleted with their topic, which is in no other count.
  test('the person’s questions for Claude are named', () => {
    const one = (id: string, topic: string | null, closedAt: string | null, project = HERE) => ({ id, topic, closedAt, project })
    const questions = [one('Q-1', 'T-1', null), one('Q-2', 'T-1', 'then'), one('Q-3', null, null), one('Q-4', 'T-1', null, '/else')]
    const ledger = { ...LEDGER, questions: questions as never }
    const said = (target: Parameters<typeof clearSummary>[1]) => clearQuestion(target.tier, clearSummary(ledger, target))
    expect(said({ tier: 'topic', project: HERE, topic: 'T-1' })).toContain('(1 open), 2 questions of yours for Claude (1 open)? Tickets')
    expect(said({ tier: 'project', project: HERE })).toContain('3 questions of yours for Claude (2 open)?')
    expect(said({ tier: 'session', project: HERE, session: 'S-1' })).not.toContain('question')
  })
})

describe('where a held item goes', () => {
  const held = { project: HERE, tracker: '', id: 'D-1' }
  const topicPath = { tier: 'topic', project: HERE, topic: 'T-1' } as const

  // Pressing m on a session, or on an item among a session's, puts the held
  // item in that session; on a topic or Unsorted, in a new session there.
  test('a session, an item in one, or a topic', () => {
    expect(moveTarget(LEDGER, held, { row: 'session', project: HERE, session: 'S-2' }, topicPath)).toEqual({ into: 'session', session: 'S-2' })
    expect(moveTarget(LEDGER, held, { row: 'item', project: HERE, tracker: 'bd', id: 'ws-2' }, topicPath)).toEqual({ into: 'session', session: 'S-2' })
    expect(moveTarget(LEDGER, held, { row: 'topic', project: HERE, topic: 'T-3' }, { tier: 'project', project: HERE })).toEqual({
      into: 'new',
      topic: 'T-3',
    })
    expect(moveTarget(LEDGER, held, { row: 'topic', project: HERE, topic: null }, { tier: 'project', project: HERE })).toEqual({
      into: 'new',
      topic: null,
    })
  })

  // Two trackers may each have an X-1, filed in different sessions: the held
  // one, and the one it is dropped beside, are found by tracker too.
  test('tickets sharing an ID are told apart', () => {
    const ledger = { ...LEDGER, items: [bead('X-1', 'S-1', { tracker: 'jira' }), bead('X-1', 'S-2', { tracker: 'azure' })] }
    const jira = { project: HERE, tracker: 'jira', id: 'X-1' }
    const azure = { ...jira, tracker: 'azure' }
    expect(moveTarget(ledger, jira, { row: 'item', ...azure }, topicPath)).toEqual({ into: 'session', session: 'S-2' })
    expect(moveTarget(ledger, azure, { row: 'item', ...jira }, topicPath)).toEqual({ into: 'session', session: 'S-1' })
    expect(isSameRow({ row: 'item', ...jira }, { row: 'item', ...azure })).toBe(false)
  })

  // Inside a session with nothing selected, the session shown is the target.
  test('the session shown, with nothing selected', () => {
    expect(moveTarget(LEDGER, held, null, { tier: 'session', project: HERE, session: 'S-4' })).toEqual({ into: 'session', session: 'S-4' })
    expect(moveTarget(LEDGER, held, null, topicPath)).toBeNull()
  })

  // Nowhere to put it: where it already is, another project, a project row,
  // or an item that has gone since it was held.
  test('nowhere to put it', () => {
    expect(moveTarget(LEDGER, held, { row: 'session', project: HERE, session: 'S-1' }, topicPath)).toBeNull()
    expect(moveTarget(LEDGER, held, { row: 'item', project: HERE, tracker: 'bd', id: 'ws-1' }, topicPath)).toBeNull()
    expect(moveTarget(LEDGER, held, { row: 'session', project: THERE, session: 'S-9' }, { tier: 'all' })).toBeNull()
    expect(moveTarget(LEDGER, held, { row: 'project', project: HERE }, { tier: 'all' })).toBeNull()
    expect(moveTarget(LEDGER, { project: HERE, tracker: '', id: 'D-404' }, { row: 'session', project: HERE, session: 'S-2' }, topicPath)).toBeNull()
  })
})
