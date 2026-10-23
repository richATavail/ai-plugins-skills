import { describe, expect, test } from 'claude-code/testing'

import { askedQuestions, bdChanges, createdIds, mentionedIds, shownBeads } from './capture'

/** Output recorded from `bd` 1.2.2 in a throwaway database whose prefix is `probe`. */
const BD = {
  create: '✓ Created issue: probe-1z1 — First probe\n  Priority: P2\n  Status: open\n',
  child: '✓ Created issue: probe-1z1.1 — Child\n  Priority: P2\n  Status: open\n',
  quick: 'probe-015\n',
  json: '{\n  "created_at": "2026-10-22T23:23:57.014349Z",\n  "id": "probe-g0c",\n  "status": "open",\n  "title": "Second probe"\n}\n',
  update: '✓ Updated issue: probe-1z1 — First probe\n',
  close: '✓ Closed probe-g0c — Second probe: Closed\n✓ Closed probe-015 — Quick probe: Closed\n',
  reopen: '↻ Reopened probe-g0c\n',
  missing: '{\n  "error": "no issues found matching the provided IDs",\n  "hint": "…",\n  "schema_version": 1\n}\n',
}

describe('which bd commands ran', () => {
  // Only commands that create or change a bead can add to or move the
  // ledger; reading commands and mere mentions of bd must not trigger a
  // capture.
  test('changing subcommands are found, in chains and after global flags', () => {
    expect(bdChanges('bd create --title="x" --description="y"')).toEqual(['create'])
    expect(bdChanges('cd /r && bd --json close ws-a1 && bd q "z"')).toEqual(['close', 'q'])
    expect(bdChanges('bd update ws-a1 --claim; bd reopen ws-b2')).toEqual(['update', 'reopen'])
  })

  test('reads and mentions are not changes', () => {
    expect(bdChanges('bd show ws-a1')).toEqual([])
    expect(bdChanges('bd list --status=open')).toEqual([])
    expect(bdChanges('echo bd close ws-a1')).toEqual([])
    expect(bdChanges('grep "bd create" notes.md')).toEqual([])
  })
})

describe('created beads', () => {
  // bd prints a new bead in one of three forms depending on the flags; a
  // form not read is a bead the ledger silently misses.
  test('every form bd prints a new bead in is read', () => {
    expect(createdIds(BD.create, 'probe')).toEqual(['probe-1z1'])
    expect(createdIds(BD.child, 'probe')).toEqual(['probe-1z1.1'])
    expect(createdIds(BD.quick, 'probe')).toEqual(['probe-015'])
    expect(createdIds(BD.json, 'probe')).toEqual(['probe-g0c'])
  })

  // A bare line is taken only when it has the project's prefix, so other
  // output that happens to look like an ID is not tracked as a bead.
  test('bare lines without the prefix are not taken', () => {
    expect(createdIds('main-branch\nprobe-015\n', 'probe')).toEqual(['probe-015'])
    expect(createdIds('probe-015\n', '')).toEqual([])
  })
})

describe('mentioned beads', () => {
  // IDs come from the output because bd resolves a typed prefix to the
  // full ID it prints; every changing form must surface its IDs.
  test('update, close and reopen output name their beads', () => {
    expect(mentionedIds(BD.update, 'probe')).toEqual(['probe-1z1'])
    expect(mentionedIds(BD.close, 'probe')).toEqual(['probe-g0c', 'probe-015'])
    expect(mentionedIds(BD.reopen, 'probe')).toEqual(['probe-g0c'])
    expect(mentionedIds(BD.child, 'probe')).toEqual(['probe-1z1.1'])
  })

  // A prefix that ends another word must not match inside it.
  test('the prefix matches only at a word boundary', () => {
    expect(mentionedIds('news-abc and ws-abc', 'ws')).toEqual(['ws-abc'])
  })
})

describe('what bd show said', () => {
  // A refresh marks every bead bd did not return as gone, so "bd found
  // none" and "bd did not answer" must never be confused.
  test('found beads, none found, and no answer are told apart', () => {
    const shown = shownBeads('[{"id":"probe-1z1","title":"First","status":"in_progress","priority":2}]')
    expect(shown).toEqual([{ id: 'probe-1z1', title: 'First', status: 'in_progress' }])
    expect(shownBeads(BD.missing)).toEqual([])
    expect(shownBeads('Error: no beads database found')).toBeNull()
    expect(shownBeads('{"error":"database is locked"}')).toBeNull()
  })
})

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
