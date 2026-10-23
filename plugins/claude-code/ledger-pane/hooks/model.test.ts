import { describe, expect, test } from 'claude-code/testing'

import type { BeadItem, DecisionItem } from '../types'
import { decisionList, noteText, promotionDescription, rowLabel, settledCount, toolRequest, viewOf } from './model'

const HERE = '/work/here'
const THERE = '/work/there'

/** A decision with every field filled in; tests override what they vary. */
const decision = (id: string, overrides: Partial<DecisionItem> = {}): DecisionItem => ({
  project: HERE,
  id,
  kind: 'decision',
  title: `Decision ${id}`,
  status: 'open',
  options: [],
  resolution: null,
  promotedTo: null,
  source: 'tool',
  sessionId: 's1',
  createdAt: '2026-10-22T00:00:00Z',
  updatedAt: '2026-10-22T00:00:00Z',
  settledAt: null,
  ...overrides,
})

/** A bead with every field filled in; tests override what they vary. */
const bead = (id: string, overrides: Partial<BeadItem> = {}): BeadItem => ({
  project: HERE,
  id,
  kind: 'bead',
  title: `Bead ${id}`,
  status: 'open',
  source: 'shell',
  sessionId: 's1',
  createdAt: '2026-10-22T00:00:00Z',
  updatedAt: '2026-10-22T00:00:00Z',
  settledAt: null,
  ...overrides,
})

describe('the pane’s groups', () => {
  const items = [
    bead('ws-a1'),
    decision('D-AAAA'),
    bead('ws-b2', { status: 'closed' }),
    decision('D-BBBB', { status: 'resolved' }),
    bead('ws-c3', { status: 'gone' }),
    decision('D-CCCC', { project: THERE }),
  ]

  // Decisions wait on the person, so they lead the outstanding group; the
  // settled group stays empty until asked for, and other projects stay out.
  test('decisions lead, settled items wait to be asked for, other projects stay out', () => {
    const view = viewOf(items, { project: HERE, isShowingSettled: false, isShowingAllProjects: false })
    expect(view.outstanding.map(item => item.id)).toEqual(['D-AAAA', 'ws-a1'])
    expect(view.settled).toEqual([])
    expect(settledCount(items, { project: HERE, isShowingSettled: false, isShowingAllProjects: false })).toBe(3)
  })

  // Closed and gone beads, resolved decisions: all settled.
  test('the settled group and every project are shown when asked', () => {
    const view = viewOf(items, { project: HERE, isShowingSettled: true, isShowingAllProjects: true })
    expect(view.outstanding.map(item => item.id)).toEqual(['D-AAAA', 'D-CCCC', 'ws-a1'])
    expect(view.settled.map(item => item.id)).toEqual(['ws-b2', 'D-BBBB', 'ws-c3'])
  })
})

describe('row labels', () => {
  // The mark, the status and the carried-over sign are how a row is read
  // at a glance; a long title must be cut, not wrap the row.
  test('labels carry mark, status, origin and project, and are cut to width', () => {
    expect(rowLabel(decision('D-AAAA'), false, false, 80)).toBe('? D-AAAA Decision D-AAAA')
    expect(rowLabel(bead('ws-a1', { status: 'in_progress' }), false, true, 80)).toBe('● ws-a1 Bead ws-a1 [in_progress] ↩')
    expect(rowLabel(decision('D-AAAA', { project: THERE }), true, false, 80)).toBe('? there: D-AAAA Decision D-AAAA')
    expect(rowLabel(decision('D-AAAA', { title: 'x'.repeat(100) }), false, false, 20)).toHaveLength(20)
  })
})

describe('what Claude is told', () => {
  // The note is the only way Claude learns what the person changed in the
  // pane; each action must read as what happened.
  test('the person’s changes become one note', () => {
    const text = noteText([
      { itemId: 'D-AAAA', title: 'Which store?', action: 'resolved', detail: 'SQLite' },
      { itemId: 'D-BBBB', title: 'Rename?', action: 'dropped', detail: null },
      { itemId: 'D-CCCC', title: 'Keys', action: 'promoted', detail: 'ws-z9' },
      { itemId: 'ws-a1', title: 'Fix', action: 'untracked', detail: null },
    ])
    expect(text).toBe(
      [
        'Since your last turn, the person changed the decision ledger:',
        '- resolved D-AAAA (Which store?): SQLite',
        '- dropped D-BBBB (Rename?)',
        '- promoted D-CCCC (Keys) to bead ws-z9',
        '- stopped tracking ws-a1 (Fix)',
      ].join('\n'),
    )
    expect(noteText([])).toBeNull()
  })

  // list is how Claude recovers the open decisions after compaction.
  test('list names this project’s open decisions with their options', () => {
    const items = [decision('D-AAAA', { options: ['a', 'b'] }), decision('D-BBBB', { status: 'resolved' }), decision('D-CCCC', { project: THERE })]
    expect(decisionList(items, HERE)).toBe('D-AAAA: Decision D-AAAA (options: a; b)')
    expect(decisionList([], HERE)).toBe('No open decisions.')
  })
})

describe('the tool’s input', () => {
  // The model writes this input; a malformed call must be refused with a
  // sentence saying what is missing, not recorded half-formed.
  test('well-formed calls become requests', () => {
    expect(toolRequest({ action: 'open', title: ' Which? ', options: ['a', 3, 'b'] })).toEqual({ action: 'open', title: 'Which?', options: ['a', 'b'] })
    expect(toolRequest({ action: 'resolve', id: 'D-AAAA', resolution: 'a' })).toEqual({ action: 'resolve', id: 'D-AAAA', resolution: 'a' })
    expect(toolRequest({ action: 'drop', id: 'D-AAAA' })).toEqual({ action: 'drop', id: 'D-AAAA', reason: null })
    expect(toolRequest({ action: 'list' })).toEqual({ action: 'list' })
  })

  test('malformed calls are refused', () => {
    expect(toolRequest({ action: 'open' })).toEqual({ refusal: 'open needs a title.' })
    expect(toolRequest({ action: 'resolve', id: 'D-AAAA' })).toHaveProperty('refusal')
    expect(toolRequest({ action: 'close' })).toHaveProperty('refusal')
  })
})

describe('promotion', () => {
  // The bead a decision becomes must carry what was weighed and decided.
  test('the bead’s description holds the options and the resolution', () => {
    expect(promotionDescription(decision('D-AAAA', { options: ['a', 'b'], resolution: 'a' }))).toBe(
      'Options considered:\n- a\n- b\n\nDecided: a\n\nRecorded in the session ledger as D-AAAA.',
    )
  })
})
