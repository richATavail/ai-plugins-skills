import { describe, expect, test } from 'claude-code/testing'

import type { BeadItem, DecisionItem, LedgerSession, Topic } from '../types'
import {
  answerLine,
  answerPlace,
  answerText,
  countLabel,
  dayLabel,
  decisionDetail,
  decisionList,
  draftedReply,
  noteText,
  PROMPT_SECTION,
  projectNamed,
  promotionDescription,
  replyText,
  namedAfter,
  rowLabel,
  TOOL_SCHEMA,
  toolRequest,
  topicInstruction,
  wrapDetail,
} from './model'

const HERE = '/work/here'
const THERE = '/work/there'

/** A ledger session with every field filled in; tests override what they vary. */
const session = (id: string, overrides: Partial<LedgerSession> = {}): LedgerSession => ({
  project: HERE,
  id,
  topic: null,
  name: `Session ${id}`,
  nameSource: 'prompt',
  topicAskedAt: null,
  firstPrompt: null,
  createdAt: '2026-10-22T00:00:00Z',
  updatedAt: '2026-10-22T00:00:00Z',
  ...overrides,
})

/** A decision with every field filled in; tests override what they vary. */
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
  createdAt: '2026-10-22T00:00:00Z',
  updatedAt: '2026-10-22T00:00:00Z',
  settledAt: null,
  ...overrides,
})

/** A bead with every field filled in; tests override what they vary. */
const bead = (id: string, overrides: Partial<BeadItem> = {}): BeadItem => ({
  project: HERE,
  id,
  ledgerSession: 'S-0001',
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

describe('row labels', () => {
  // The mark, the status and the carried-over sign are how a row is read
  // at a glance; a long title is kept whole, for the pane to wrap, since a
  // cut one cannot be read anywhere.
  test('labels carry mark, status and origin, and the whole title', () => {
    expect(rowLabel(decision('D-AAAA'), false)).toBe('? D-AAAA Decision D-AAAA')
    expect(rowLabel(bead('ws-a1', { status: 'in_progress' }), true)).toBe('● ws-a1 Bead ws-a1 [in_progress] ↩')
    expect(rowLabel(decision('D-AAAA', { status: 'dropped' }), false)).toBe('✗ D-AAAA Decision D-AAAA')
    expect(rowLabel(decision('D-AAAA', { title: 'x'.repeat(100) }), false)).toBe(`? D-AAAA ${'x'.repeat(100)}`)
  })

  // A tier row's counts read at a glance, and say nothing when nothing is
  // outstanding rather than a row of zeros.
  test('counts name only what is outstanding', () => {
    expect(countLabel({ decisions: 2, beads: 3 })).toBe('2 ? · 3 ●')
    expect(countLabel({ decisions: 0, beads: 1 })).toBe('1 ●')
    expect(countLabel({ decisions: 0, beads: 0 })).toBe('')
  })
})

describe('ledger session names', () => {
  // A session the plugin makes for an item is named after it, on one line;
  // a name is a label, so a pasted page must still make one.
  test('a session made for some text is named after it on one line', () => {
    expect(namedAfter('2026-10-25T12:00:00Z', 'Which\n  store?')).toBe('Oct 25 · Which store?')
    expect(namedAfter('2026-10-25T12:00:00Z', 'x'.repeat(100))).toBe(`Oct 25 · ${'x'.repeat(100)}`)
    expect(namedAfter('2026-10-25T12:00:00Z', 'x'.repeat(500))).toHaveLength('Oct 25 · '.length + 120)
    expect(namedAfter('2026-10-25T12:00:00Z', '   ')).toBe('Oct 25')
    expect(dayLabel('2026-01-02T12:00:00Z')).toBe('Jan 2')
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

  // A moved item names where it went, so Claude knows which session and
  // topic now hold it.
  test('a moved item names its new session and topic', () => {
    expect(
      noteText([{ itemId: 'D-AAAA', title: 'Which store?', action: 'moved', detail: 'S-4ABC (Oct 26 · parser) in topic "Parser"' }]),
    ).toBe(
      [
        'Since your last turn, the person changed the decision ledger:',
        '- moved D-AAAA (Which store?) to ledger session S-4ABC (Oct 26 · parser) in topic "Parser"',
      ].join('\n'),
    )
  })

  // Each kind of tier change reads as what the person did, so Claude knows
  // where its session now lives and what was cleared away.
  test('tier changes read as what happened', () => {
    const text = noteText([
      { itemId: 'T-AAAA', title: 'Parser', action: 'created', detail: null },
      { itemId: 'S-AAAA', title: 'Oct 25', action: 'attached', detail: 'Parser' },
      { itemId: 'S-AAAA', title: 'Oct 25', action: 'attached', detail: null },
      { itemId: 'T-AAAA', title: 'Parser', action: 'merged', detail: 'Lexer' },
      { itemId: 'S-BBBB', title: 'Oct 22', action: 'continued', detail: null },
      { itemId: 'T-BBBB', title: 'Lexer', action: 'cleared', detail: 'topic' },
      { itemId: 'ws-c1', title: 'Closed one', action: 'cleared', detail: 'item' },
    ])
    expect(text?.split('\n').slice(1)).toEqual([
      '- created topic T-AAAA (Parser)',
      '- attached ledger session S-AAAA (Oct 25) to topic "Parser"',
      '- moved ledger session S-AAAA (Oct 25) to Unsorted',
      '- merged topic T-AAAA (Parser) into "Lexer"',
      '- made this session continue ledger session S-BBBB (Oct 22)',
      '- cleared topic T-BBBB (Lexer) from the ledger',
      '- cleared item ws-c1 (Closed one) from the ledger',
    ])
  })

  // list is how Claude recovers the open decisions after compaction; its
  // scope widens from this session to its topic to the project, and a
  // decision from another session says which one.
  test('list answers for the scope asked, naming other sessions', () => {
    const sessions = [session('S-0001', { topic: 'T-1' }), session('S-0002', { topic: 'T-1' }), session('S-0003')]
    const items = [
      decision('D-AAAA', { options: ['a', 'b'] }),
      decision('D-BBBB', { ledgerSession: 'S-0002' }),
      decision('D-CCCC', { ledgerSession: 'S-0003' }),
      decision('D-DDDD', { status: 'resolved' }),
      decision('D-EEEE', { project: THERE }),
    ]
    const current = { project: HERE, session: 'S-0001' }
    expect(decisionList(items, sessions, current, 'session')).toBe('D-AAAA: Decision D-AAAA (options: a; b)')
    expect(decisionList(items, sessions, current, 'topic')).toBe(
      'D-AAAA: Decision D-AAAA (options: a; b)\nD-BBBB: Decision D-BBBB [S-0002 "Session S-0002"]',
    )
    expect(decisionList(items, sessions, current, 'project').split('\n')).toHaveLength(3)
    expect(decisionList(items, sessions, { project: HERE, session: 'S-0003' }, 'topic')).toBe(
      'D-CCCC: Decision D-CCCC',
    )
    expect(decisionList([], sessions, current, 'topic')).toBe('No open decisions.')
  })

  // The topic question must be put in the exact words the plugin
  // recognizes, offering at most three topics so the dialog's four-option
  // limit holds with "No topic for now".
  test('the topic instruction names the question and its options', () => {
    const text = topicInstruction(['A', 'B', 'C', 'D'])
    expect(text).toContain('question exactly "Which ledger topic should this session belong to?"')
    expect(text).toContain('header "Topic"')
    expect(text).toContain('"A", "B", "C", "No topic for now".')
    expect(topicInstruction([])).toContain('"No topic for now", "I\'ll choose in /ledger".')
  })
})

describe('what Claude is told of the tool', () => {
  // Claude only uses an action it knows of: the schema offers edit, and
  // the system prompt says when to reach for it rather than drop and reopen.
  test('the schema and the system prompt offer edit', () => {
    expect(TOOL_SCHEMA.properties.action.enum).toContain('edit')
    expect(TOOL_SCHEMA.properties.title.description).toContain('edit')
    expect(TOOL_SCHEMA.properties.options.description).toContain('replace the old list whole')
    expect(PROMPT_SECTION).toContain('action "edit"')
  })
})

describe('the tool’s input', () => {
  // The model writes this input; a malformed call must be refused with a
  // sentence saying what is missing, not recorded half-formed.
  test('well-formed calls become requests', () => {
    expect(toolRequest({ action: 'open', title: ' Which? ', options: ['a', 3, 'b'] })).toEqual({ action: 'open', title: 'Which?', options: ['a', 'b'] })
    expect(toolRequest({ action: 'resolve', id: 'D-AAAA', resolution: 'a' })).toEqual({
      action: 'resolve',
      id: 'D-AAAA',
      resolution: 'a',
      project: null,
    })
    expect(toolRequest({ action: 'drop', id: 'D-AAAA' })).toEqual({ action: 'drop', id: 'D-AAAA', reason: null, project: null })
    expect(toolRequest({ action: 'resolve', id: 'D-AAAA', resolution: 'a', project: ' there ' })).toEqual({
      action: 'resolve',
      id: 'D-AAAA',
      resolution: 'a',
      project: 'there',
    })
    expect(toolRequest({ action: 'drop', id: 'D-AAAA', project: THERE })).toEqual({
      action: 'drop',
      id: 'D-AAAA',
      reason: null,
      project: THERE,
    })
    expect(toolRequest({ action: 'edit', id: 'D-AAAA', title: ' Which, now? ' })).toEqual({
      action: 'edit',
      id: 'D-AAAA',
      title: 'Which, now?',
      options: null,
      project: null,
    })
    // A given list replaces the old one whole, so an empty one clears it.
    expect(toolRequest({ action: 'edit', id: 'D-AAAA', options: ['a', 3, 'b'], project: THERE })).toEqual({
      action: 'edit',
      id: 'D-AAAA',
      title: null,
      options: ['a', 'b'],
      project: THERE,
    })
    expect(toolRequest({ action: 'edit', id: 'D-AAAA', options: [] })).toEqual({
      action: 'edit',
      id: 'D-AAAA',
      title: null,
      options: [],
      project: null,
    })
    expect(toolRequest({ action: 'list' })).toEqual({ action: 'list', scope: 'topic' })
    expect(toolRequest({ action: 'list', scope: 'project' })).toEqual({ action: 'list', scope: 'project' })
  })

  test('malformed calls are refused', () => {
    expect(toolRequest({ action: 'open' })).toEqual({ refusal: 'open needs a title.' })
    expect(toolRequest({ action: 'resolve', id: 'D-AAAA' })).toHaveProperty('refusal')
    expect(toolRequest({ action: 'close' })).toHaveProperty('refusal')
    expect(toolRequest({ action: 'edit', title: 'Which?' })).toEqual({ refusal: 'edit needs the decision id.' })
    expect(toolRequest({ action: 'edit', id: 'D-AAAA' })).toEqual({ refusal: 'edit needs a new title, new options, or both.' })
    expect(toolRequest({ action: 'edit', id: 'D-AAAA', title: '  ' })).toHaveProperty('refusal')
    expect(toolRequest({ action: 'list', scope: 'everything' })).toHaveProperty('refusal')
  })
})

describe('naming a project', () => {
  // Claude settles a decision the person answered from another project's
  // tier by naming that project as the pane does, or by its root; a name
  // two projects share must not settle a decision in the wrong one.
  test('a root or an unshared folder name finds the project', () => {
    expect(projectNamed(THERE, [HERE, THERE])).toEqual({ root: THERE })
    expect(projectNamed('there', [HERE, THERE])).toEqual({ root: THERE })
  })

  test('a shared name is refused with both roots, and an unknown one is refused', () => {
    expect(projectNamed('there', [HERE, THERE, '/elsewhere/there'])).toEqual({
      refusal: 'More than one project is named there: /work/there, /elsewhere/there. Give its root instead.',
    })
    expect(projectNamed('/elsewhere/there', [HERE, THERE, '/elsewhere/there'])).toEqual({ root: '/elsewhere/there' })
    expect(projectNamed('nowhere', [HERE, THERE])).toEqual({ refusal: 'No project nowhere in the ledger.' })
  })
})

describe('answering from the pane', () => {
  /** A topic of this project; tests name it. */
  const topic = (id: string, name: string): Topic => ({
    project: HERE,
    id,
    name,
    archivedAt: null,
    createdAt: '2026-10-22T00:00:00Z',
    updatedAt: '2026-10-22T00:00:00Z',
  })
  const asked = decision('D-A9Z6', {
    title: 'How does the path reach the caller?',
    options: ['(a) The suffix stage returns it', '(b) The caller derives it'],
    ledgerSession: 'S-6VMD',
  })

  // Claude must find the decision from the text alone, even one of another
  // project: the place names the project first, then the topic or
  // Unsorted, then the ledger session.
  test('the place names project, topic or Unsorted, and session', () => {
    const filed = [session('S-6VMD', { topic: 'T-0001', name: 'Nov 21' })]
    expect(answerPlace(asked, filed, [topic('T-0001', 'code-spec-changes')])).toBe('here › code-spec-changes › S-6VMD "Nov 21"')
    expect(answerPlace(asked, [session('S-6VMD', { name: 'Nov 21' })], [])).toBe('here › Unsorted › S-6VMD "Nov 21"')
  })

  // The answer carries the question and the option whole, and says the
  // decision is still open, so Claude knows it is its to settle.
  test('an answer carries the decision, the question and the option', () => {
    expect(answerText(asked, 'here › Unsorted › S-6VMD "Nov 21"', '(b) The caller derives it')).toBe(
      'From the ledger pane: answering D-A9Z6 in here › Unsorted › S-6VMD "Nov 21", still open.\n' +
        'Question: How does the path reach the caller?\n' +
        'Answer: (b) The caller derives it',
    )
    expect(answerText(asked, 'here › Unsorted › S-6VMD "Nov 21"', null).split('\n')[2]).toBe('Answer: ')
  })

  // A reply drafted from Something else… and sent is recorded against its
  // decision with what the person wrote after Answer:, however many lines;
  // any other prompt, or one naming a decision that is settled or not in
  // that project, is not.
  test('a sent draft is known by its opening line, and its reply kept whole', () => {
    const draft = answerText(asked, 'here › Unsorted › S-6VMD "Nov 21"', null) + 'neither:\nuse a third way '
    expect(draftedReply(draft, [asked])).toEqual({ key: { project: HERE, id: 'D-A9Z6' }, text: 'neither:\nuse a third way' })
    expect(draftedReply('neither, use a third way', [asked])).toBeNull()
    expect(draftedReply(draft, [{ ...asked, status: 'resolved' }])).toBeNull()
    expect(draftedReply(draft, [{ ...asked, project: THERE }])).toBeNull()
  })

  // The pane shows what was sent and that Claude has yet to settle it, so
  // the person does not answer twice; once settled the line goes.
  test('the awaiting line names the answer sent, and goes once settled', () => {
    const at = '2026-12-05T15:00:00Z'
    expect(answerLine({ ...asked, answer: { kind: 'option', option: '(b) The caller derives it', at } })).toBe(
      'Answered (b), Dec 5 · awaiting Claude',
    )
    expect(answerLine(decision('D-BBBB', { options: ['Yes', 'No'], answer: { kind: 'option', option: 'No', at } }))).toBe(
      'Answered option 2, Dec 5 · awaiting Claude',
    )
    expect(answerLine({ ...asked, answer: { kind: 'reply', text: 'sideways', at } })).toBe(
      'Answered with a reply, Dec 5 · awaiting Claude',
    )
    expect(answerLine(asked)).toBeNull()
    expect(answerLine({ ...asked, status: 'resolved', answer: { kind: 'reply', text: 'sideways', at } })).toBeNull()
  })

  // The person must see what they replied, not only that they did; an
  // option names itself in the line above, so it has no text here.
  test('a reply shows its text while it awaits Claude', () => {
    const at = '2026-12-05T15:00:00Z'
    expect(replyText({ ...asked, answer: { kind: 'reply', text: 'sideways', at } })).toBe('sideways')
    expect(replyText({ ...asked, answer: { kind: 'option', option: '(a) The suffix stage returns it', at } })).toBeNull()
    expect(replyText({ ...asked, status: 'dropped', answer: { kind: 'reply', text: 'sideways', at } })).toBeNull()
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

describe('detail', () => {
  // A decision's detail is everything the row leaves out: what was weighed,
  // how it ended, where it came from, and the bead it became.
  test('a decision’s detail names options, outcome, origin and promotion', () => {
    const item = decision('D-AAAA', { options: ['a', 'b'], status: 'resolved', resolution: 'a', promotedTo: 'ws-k2', createdAt: '2026-10-22T12:00:00Z' })
    expect(decisionDetail(item, [session('S-0001')]).split('\n')).toEqual([
      'Options: a; b',
      'Resolved: a',
      'Raised in S-0001 "Session S-0001" by Claude Code session s1, Oct 22',
      'Promoted to ws-k2',
    ])
    expect(decisionDetail(decision('D-BBBB'), []).split('\n').slice(0, 2)).toEqual(['No options were offered', 'Open'])
  })

  // Claude may reword a decision after the person has read it; the detail
  // says so, so a changed question is not mistaken for the one first asked.
  test('an edited decision’s detail says when Claude edited it', () => {
    const item = decision('D-DDDD', { editedAt: '2026-12-14T09:00:00Z' })
    expect(decisionDetail(item, []).split('\n')).toContain('Edited by Claude, Dec 14')
    expect(decisionDetail(decision('D-EEEE'), []).split('\n').some(line => line.startsWith('Edited'))).toBe(false)
  })

  // An open decision's options are drawn as rows to press; listing them
  // as text too would show each twice.
  test('an open decision with options leaves them out of its text', () => {
    expect(decisionDetail(decision('D-CCCC', { options: ['a', 'b'] }), []).split('\n')[0]).toBe('Open')
  })

  // bd pads its lines and leaves blank lines behind; the pane must show
  // its text without either, and never wider than the pane.
  test('detail text is trimmed and wrapped to the pane', () => {
    expect(wrapDetail('\nTitle   \n\n\n  one two three four   \n\n\n', 12)).toEqual(['Title', '', '  one two', 'three four'])
    expect(wrapDetail('abcdefghij', 4)).toEqual(['abcd', 'efgh', 'ij'])
  })
})
