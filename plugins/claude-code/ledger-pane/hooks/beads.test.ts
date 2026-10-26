import { describe, expect, test } from 'claude-code/testing'

import type { CommandResult, CommandRunner } from '../types'
import { BEADS } from './beads'

/**
 * Output recorded from `bd` 1.2.2 in a throwaway database whose prefix is
 * `probe`, and found unchanged in `bd` 1.3.1; `show` and `showMissing` are
 * 1.3.1's text form, which the pane's detail shows.
 */
const BD = {
  create: '✓ Created issue: probe-1z1 — First probe\n  Priority: P2\n  Status: open\n',
  child: '✓ Created issue: probe-1z1.1 — Child\n  Priority: P2\n  Status: open\n',
  quick: 'probe-015\n',
  json: '{\n  "created_at": "2026-10-22T23:23:57.014349Z",\n  "id": "probe-g0c",\n  "status": "open",\n  "title": "Second probe"\n}\n',
  update: '✓ Updated issue: probe-1z1 — First probe\n',
  close: '✓ Closed probe-g0c — Second probe: Closed\n✓ Closed probe-015 — Quick probe: Closed\n',
  reopen: '↻ Reopened probe-g0c\n',
  missing: '{\n  "error": "no issues found matching the provided IDs",\n  "hint": "…",\n  "schema_version": 1\n}\n',
  show:
    '○ probe-gcc · First probe   [P2 · OPEN]\nCreated by: pat · Type: task\nCreated: 2026-10-26 · Updated: 2026-10-26\n\n' +
    'DESCRIPTION\n\n  Line one of the description, which is long enough to see whether bd wraps   \n' +
    '  text at some width or leaves it alone.                                      \n\n\n\n',
  showMissing:
    "Issue probe-zzz not found\nHint: this ID may have never existed, or may reference a deleted/purged record with no trace left in the live database — try 'bd history probe-zzz'\n",
}

/** What one stood-in command was asked: its argv, folder and added environment. */
type Asked = { argv: readonly string[]; cwd: string; env: Readonly<Record<string, string>> | undefined }

/**
 * A command runner answering from recordings: `answer` maps each argv to
 * what it printed, and every call is kept to be checked.
 */
function recorded(answer: (argv: readonly string[]) => CommandResult): { run: CommandRunner; asked: Asked[] } {
  const asked: Asked[] = []
  return {
    asked,
    run: async (argv, cwd, env) => {
      asked.push({ argv, cwd, env })
      return answer(argv)
    },
  }
}

const ok = (stdout: string): CommandResult => ({ exitCode: 0, stdout, stderr: '' })

describe('which bd commands ran', () => {
  // Only commands that create or change a bead can add to or move the
  // ledger; reading commands and mere mentions of bd must not trigger a
  // capture.
  test('changing subcommands are found, in chains and after global flags', () => {
    expect(BEADS.effectOf('bd create --title="x" --description="y"')).toEqual({ isCreating: true, isChanging: true })
    expect(BEADS.effectOf('cd /r && bd --json close ws-a1 && bd q "z"')).toEqual({ isCreating: true, isChanging: true })
    expect(BEADS.effectOf('bd update ws-a1 --claim; bd reopen ws-b2')).toEqual({ isCreating: false, isChanging: true })
  })

  test('reads and mentions are not changes', () => {
    const none = { isCreating: false, isChanging: false }
    expect(BEADS.effectOf('bd show ws-a1')).toEqual(none)
    expect(BEADS.effectOf('bd list --status=open')).toEqual(none)
    expect(BEADS.effectOf('echo bd close ws-a1')).toEqual(none)
    expect(BEADS.effectOf('grep "bd create" notes.md')).toEqual(none)
  })
})

describe('created beads', () => {
  // bd prints a new bead in one of three forms depending on the flags; a
  // form not read is a bead the ledger silently misses.
  test('every form bd prints a new bead in is read', () => {
    expect(BEADS.createdIds(BD.create, 'probe')).toEqual(['probe-1z1'])
    expect(BEADS.createdIds(BD.child, 'probe')).toEqual(['probe-1z1.1'])
    expect(BEADS.createdIds(BD.quick, 'probe')).toEqual(['probe-015'])
    expect(BEADS.createdIds(BD.json, 'probe')).toEqual(['probe-g0c'])
  })

  // A bare line is taken only when it has the project's prefix, so other
  // output that happens to look like an ID is not tracked as a bead.
  test('bare lines without the prefix are not taken', () => {
    expect(BEADS.createdIds('main-branch\nprobe-015\n', 'probe')).toEqual(['probe-015'])
    expect(BEADS.createdIds('probe-015\n', '')).toEqual([])
  })
})

describe('mentioned beads', () => {
  // IDs come from the output because bd resolves a typed prefix to the
  // full ID it prints; every changing form must surface its IDs.
  test('update, close and reopen output name their beads', () => {
    expect(BEADS.mentionedIds(BD.update, 'probe')).toEqual(['probe-1z1'])
    expect(BEADS.mentionedIds(BD.close, 'probe')).toEqual(['probe-g0c', 'probe-015'])
    expect(BEADS.mentionedIds(BD.reopen, 'probe')).toEqual(['probe-g0c'])
    expect(BEADS.mentionedIds(BD.child, 'probe')).toEqual(['probe-1z1.1'])
  })

  // A prefix that ends another word must not match inside it.
  test('the prefix matches only at a word boundary', () => {
    expect(BEADS.mentionedIds('news-abc and ws-abc', 'ws')).toEqual(['ws-abc'])
  })
})

describe('what bd show said', () => {
  // A refresh marks every bead bd did not return as gone, so "bd found
  // none" and "bd did not answer" must never be confused.
  test('found beads, none found, and no answer are told apart', async () => {
    const states = (stdout: string) => BEADS.states(recorded(() => ok(stdout)).run, '/work', ['probe-1z1'])
    expect(await states('[{"id":"probe-1z1","title":"First","status":"in_progress","priority":2}]')).toEqual([
      { id: 'probe-1z1', title: 'First', status: 'in_progress' },
    ])
    expect(await states(BD.missing)).toEqual([])
    expect(await states('Error: no beads database found')).toBeNull()
    expect(await states('{"error":"database is locked"}')).toBeNull()
  })

  // The refresh asks for every bead in one call, in the project's folder.
  test('states are asked in one call, in the project', async () => {
    const stand = recorded(() => ok('[]'))
    await BEADS.states(stand.run, '/work', ['probe-a', 'probe-b'])
    expect(stand.asked).toEqual([{ argv: ['bd', 'show', '--json', 'probe-a', 'probe-b'], cwd: '/work', env: undefined }])
  })
})

describe('a bead’s detail', () => {
  // The pane shows bd's own text, asked without color so no escape codes
  // reach the pane; a missing bead says why rather than showing nothing.
  test('the text form, without color, or why there is none', async () => {
    const found = recorded(() => ok(BD.show))
    expect(await BEADS.detail(found.run, '/work', 'probe-gcc')).toEqual({ text: BD.show })
    expect(found.asked[0]?.env).toEqual({ NO_COLOR: '1' })
    const missing = recorded(() => ({ exitCode: 1, stdout: '', stderr: BD.showMissing }))
    expect(await BEADS.detail(missing.run, '/work', 'probe-zzz')).toEqual({ failure: 'Issue probe-zzz not found' })
    const absent: CommandRunner = async () => {
      throw new Error('bd: not found')
    }
    expect(await BEADS.detail(absent, '/work', 'probe-zzz')).toEqual({ failure: 'could not run bd: Error: bd: not found' })
  })
})

describe('promotion', () => {
  // A promotion is the one write the ledger makes to bd; it must create a
  // decision bead and hand back the ID bd printed, or say why it could not.
  test('creates a decision bead and returns its ID', async () => {
    const stand = recorded(() => ok('probe-k2\n'))
    expect(await BEADS.createDecision(stand.run, '/work', 'Which store?', 'Decided: SQLite')).toEqual({ id: 'probe-k2' })
    expect(stand.asked[0]?.argv).toEqual([
      'bd',
      'create',
      '--type=decision',
      '--title=Which store?',
      '--description=Decided: SQLite',
      '--silent',
    ])
    const refused = recorded(() => ({ exitCode: 1, stdout: '', stderr: 'Error: no database' }))
    expect(await BEADS.createDecision(refused.run, '/work', 'x', 'y')).toEqual({ failure: 'bd create failed: Error: no database' })
  })
})
