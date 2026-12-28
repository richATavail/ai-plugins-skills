import { describe, expect, test } from 'claude-code/testing'

import type { CommandResult, CommandRunner } from '../types'
import { BEADS } from './beads.ts'

/**
 * Output recorded from `bd` 1.2.2 in a throwaway database whose prefix is
 * `probe`, and found unchanged in `bd` 1.3.1; `show` and `showMissing` are
 * 1.3.1's text form, which the pane's detail shows, and `list…` are 1.3.1's
 * `bd list --json --id` (with the owner and author fields left out).
 */
const BD = {
  create: '✓ Created issue: probe-1z1 — First probe\n  Priority: P2\n  Status: open\n',
  child: '✓ Created issue: probe-1z1.1 — Child\n  Priority: P2\n  Status: open\n',
  quick: 'probe-015\n',
  json: '{\n  "created_at": "2026-10-22T23:23:57.014349Z",\n  "id": "probe-g0c",\n  "status": "open",\n  "title": "Second probe"\n}\n',
  update: '✓ Updated issue: probe-1z1 — First probe\n',
  close: '✓ Closed probe-g0c — Second probe: Closed\n✓ Closed probe-015 — Quick probe: Closed\n',
  reopen: '↻ Reopened probe-g0c\n',
  list:
    '[\n  {\n    "id": "probe-ul1",\n    "title": "Blocked probe",\n    "status": "blocked",\n    "priority": 2,\n' +
    '    "issue_type": "task",\n    "created_at": "2026-10-26T12:41:55Z",\n    "updated_at": "2026-10-26T12:42:04Z",\n' +
    '    "dependency_count": 0,\n    "dependent_count": 0,\n    "comment_count": 0\n  }\n]\n',
  listNone: '[]\n',
  listNoDatabase:
    "Error: no beads database found\nHint: run 'bd where' to inspect the resolved workspace, or 'bd init' to create a new database\n",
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

  // Claude sets variables in front of a command, such as a PATH that finds
  // bd; a bead made that way must not be missed.
  test('changing subcommands are found after variables set for them', () => {
    const create = { isCreating: true, isChanging: true }
    expect(BEADS.effectOf('PATH="/opt/homebrew/bin:$PATH" bd create --title=x')).toEqual(create)
    expect(BEADS.effectOf("cd /r; A=1 B='two words' C= bd q z")).toEqual(create)
    expect(BEADS.effectOf('X="a \\" b"/c bd create y')).toEqual(create)
    expect(BEADS.effectOf('export A=1\nBD_ACTOR=me bd close ws-a1')).toEqual({ isCreating: false, isChanging: true })
    // A bead made inside a variable's value, then changed by a second command.
    expect(BEADS.effectOf('ID="$(bd create --title=x --silent)"\nbd update "$ID" --claim')).toEqual(create)
    expect(BEADS.effectOf('ID="$(bd q x)" bd update y')).toEqual(create)
    expect(BEADS.effectOf('cd /r\n\n  bd q x')).toEqual(create)
  })

  // Claude makes several beads at once with a loop or a function of its own,
  // so missing one of these misses them all.
  test('changing subcommands are found in loops, branches and functions', () => {
    const create = { isCreating: true, isChanging: true }
    const change = { isCreating: false, isChanging: true }
    expect(BEADS.effectOf('for t in a b; do bd create --title="$t"; done')).toEqual(create)
    expect(BEADS.effectOf('mk(){ bd create --title="$1"; }; mk one; mk two')).toEqual(create)
    expect(BEADS.effectOf('mk() {\tbd q "$1"; }')).toEqual(create)
    expect(BEADS.effectOf('for i in a b; do A=1 bd --json close $i; done')).toEqual(change)
    expect(BEADS.effectOf('if true; then bd close a; else bd reopen a; fi')).toEqual(change)
    expect(BEADS.effectOf('if false; then true; else  bd update a; fi')).toEqual(change)
    expect(BEADS.effectOf('for i in a; do { bd update $i; }; done')).toEqual(change)
    expect(BEADS.effectOf('A=${X} B={a,b} bd close a')).toEqual(change)
    expect(BEADS.effectOf('mk() { A="{ x" bd q y; }')).toEqual(create)
  })

  test('reads and mentions are not changes', () => {
    const none = { isCreating: false, isChanging: false }
    expect(BEADS.effectOf('bd show ws-a1')).toEqual(none)
    expect(BEADS.effectOf('bd list --status=open')).toEqual(none)
    expect(BEADS.effectOf('echo bd close ws-a1')).toEqual(none)
    expect(BEADS.effectOf('grep "bd create" notes.md')).toEqual(none)
    expect(BEADS.effectOf('A=1 bd show ws-a1')).toEqual(none)
    expect(BEADS.effectOf('for i in a; do bd show $i; done')).toEqual(none)
    expect(BEADS.effectOf('echo do bd close ws-a1')).toEqual(none)
    expect(BEADS.effectOf('redo bd close ws-a1; undo bd close ws-a1')).toEqual(none)
    expect(BEADS.effectOf('echo {bd create,x}')).toEqual(none)
    expect(BEADS.effectOf('A=1 echo bd close ws-a1')).toEqual(none)
    expect(BEADS.effectOf('A="1 bd close ws-a1"')).toEqual(none)
    // Long and never matching: it must be given up on at once, not tried every way.
    const start = Date.now()
    expect(BEADS.effectOf(`${'A=b"c"\'d\' '.repeat(5000)}x`)).toEqual(none)
    expect(BEADS.effectOf(`A=${'"'.repeat(20001)}`)).toEqual(none)
    expect(BEADS.effectOf('\nA=1'.repeat(20_000))).toEqual(none)
    expect(BEADS.effectOf('\n'.repeat(80_000))).toEqual(none)
    expect(BEADS.effectOf(`;${'do '.repeat(30_000)}`)).toEqual(none)
    expect(BEADS.effectOf('; do'.repeat(20_000))).toEqual(none)
    expect(BEADS.effectOf('{ '.repeat(40_000))).toEqual(none)
    expect(BEADS.effectOf('A={ '.repeat(25_000))).toEqual(none)
    expect(BEADS.effectOf(`{ A='"' A="`.repeat(9_000))).toEqual(none)
    expect(BEADS.effectOf(`bd ${'--a '.repeat(25)}list`)).toEqual(none)
    expect(BEADS.effectOf(`bd ${'--a '.repeat(12_000)}list`)).toEqual(none)
    expect(Date.now() - start).toBeLessThan(1000)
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

describe('which statuses are open', () => {
  // A bead in progress or blocked still waits on someone; only closed is
  // done, and one read as open or closed wrongly is listed or hidden wrongly.
  test('every status but closed', () => {
    expect(['open', 'in_progress', 'blocked', 'deferred', 'pinned', 'closed'].filter(status => !BEADS.isOpen(status))).toEqual(['closed'])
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

describe('what bd list said of tracked beads', () => {
  // A refresh marks every bead bd did not return as gone, so "bd found
  // none" and "bd did not answer" must never be confused.
  test('found beads, none found, and no answer are told apart', async () => {
    const states = (result: CommandResult) => BEADS.states(recorded(() => result).run, '/work', ['probe-ul1'])
    expect(await states(ok(BD.list))).toEqual({ states: [{ id: 'probe-ul1', title: 'Blocked probe', status: 'blocked' }] })
    expect(await states(ok(BD.listNone))).toEqual({ states: [] })
    expect(await states({ exitCode: 1, stdout: '', stderr: BD.listNoDatabase })).toEqual({
      failure: 'Error: no beads database found',
    })
    expect(await states(ok('{"error":"database is locked"}'))).toEqual({ failure: 'bd list exited 0 without a list' })
  })

  // A timeout rejects the run; it is a failure to say, not an empty answer.
  test('a command that cannot run or times out is a failure', async () => {
    const late: CommandRunner = async () => {
      throw new Error('timed out')
    }
    expect(await BEADS.states(late, '/work', ['probe-ul1'])).toEqual({ failure: 'could not run bd: Error: timed out' })
  })

  // One call for every bead, in the project's folder, asking for each
  // whatever its state: bd show cost seconds a bead, and bd list hides
  // closed and ephemeral beads, and caps --id at 50, unless told not to.
  test('states are asked in one call, in the project, for every state', async () => {
    const stand = recorded(() => ok('[]'))
    await BEADS.states(stand.run, '/work', ['probe-a', 'probe-b.1'])
    expect(stand.asked).toEqual([
      {
        argv: ['bd', 'list', '--json', '--all', '--include-ephemeral', '--limit', '0', '--id', 'probe-a,probe-b.1'],
        cwd: '/work',
        env: undefined,
      },
    ])
  })

  // bd 1.2.2 does not know the option for ephemeral beads and lists none of
  // them. Those it leaves out are asked for by name, since a bead bd is taken
  // not to have is marked gone.
  describe('with a bd that has no option for ephemeral beads', () => {
    const [plain, short] = [
      { id: 'probe-a', title: 'Plain', status: 'open' },
      { id: 'probe-wisp-b', title: 'Short', status: 'in_progress' },
    ]
    const older = (show: CommandResult) =>
      recorded(argv =>
        argv.includes('--include-ephemeral')
          ? { exitCode: 1, stdout: '', stderr: 'Error: unknown flag: --include-ephemeral\n' }
          : argv[1] === 'list'
            ? ok(JSON.stringify([plain]))
            : show,
      )
    const missing = {
      exitCode: 1,
      stdout: '{\n  "error": "no issues found matching the provided IDs",\n  "schema_version": 1\n}\n',
      stderr: 'Error fetching probe-wisp-b: no issue found matching "probe-wisp-b"\n',
    }

    test('those the list leaves out are asked for in one call', async () => {
      const stand = older({ ...ok(JSON.stringify([short])), stderr: 'Error fetching probe-c: no issue found matching "probe-c"\n' })
      expect(await BEADS.states(stand.run, '/work', ['probe-a', 'probe-wisp-b', 'probe-c'])).toEqual({ states: [plain, short] })
      expect(stand.asked.slice(1).map(one => one.argv)).toEqual([
        ['bd', 'list', '--json', '--all', '--limit', '0', '--id', 'probe-a,probe-wisp-b,probe-c'],
        ['bd', 'show', 'probe-wisp-b', 'probe-c', '--json'],
      ])
    })

    test('one bd does not have is none, and no answer is a failure', async () => {
      const ids = ['probe-a', 'probe-wisp-b']
      expect(await BEADS.states(older(missing).run, '/work', ids)).toEqual({ states: [plain] })
      const locked = { exitCode: 1, stdout: '', stderr: 'Error: database is locked\n' }
      expect(await BEADS.states(older(locked).run, '/work', ids)).toEqual({ failure: 'Error: database is locked' })
      // It ends well when it could show any, whatever became of the rest.
      const partly = { ...ok('[]'), stderr: 'Error fetching probe-wisp-b: database is locked\n' }
      expect(await BEADS.states(older(partly).run, '/work', ids)).toEqual({ failure: 'Error fetching probe-wisp-b: database is locked' })
    })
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
    expect(await BEADS.create(stand.run, '/work', 'decision', 'Which store?', 'Decided: SQLite')).toEqual({ id: 'probe-k2' })
    expect(stand.asked[0]?.argv).toEqual([
      'bd',
      'create',
      '--type=decision',
      '--title=Which store?',
      '--description=Decided: SQLite',
      '--silent',
    ])
    const refused = recorded(() => ({ exitCode: 1, stdout: '', stderr: 'Error: no database' }))
    expect(await BEADS.create(refused.run, '/work', 'task', 'x', 'y')).toEqual({ failure: 'bd create failed: Error: no database' })
  })
})
