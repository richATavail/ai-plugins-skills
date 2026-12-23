import { expect, test } from 'claude-code/testing'

import type { Entry, Marks, RunView } from '../types'
import type { Found } from './tree'
import {
  cycleMark,
  dropMissing,
  effectiveMark,
  folderEntries,
  isAwaitedRun,
  markCounts,
  parseBuildFolders,
  reviewArgs,
  rowLabel,
  treeRows,
} from './tree'

const folder = (path: string, note = ''): Entry => ({ path, isFolder: true, note, isIgnored: false, isAside: false, isFixed: false })
const file = (path: string): Entry => ({ path, isFolder: false, note: '', isIgnored: false, isAside: false, isFixed: false })
const args = (marks: Marks, cwd = '/r') => reviewArgs(marks, false, '/r', cwd)

test('pressing a row goes from unset to picked to excluded and back', () => {
  expect(cycleMark({}, 'src')).toEqual({ src: 'picked' })
  expect(cycleMark({ src: 'picked' }, 'src')).toEqual({ src: 'excluded' })
  expect(cycleMark({ src: 'excluded', lib: 'picked' }, 'src')).toEqual({ lib: 'picked' })
})

test('the nearest mark decides, and a similar name is not a parent', () => {
  // The pane must show what the command will do, so its rule is the same.
  const marks: Marks = { src: 'picked', 'src/gen': 'excluded', 'src/gen/keep.ts': 'picked' }
  expect(effectiveMark(marks, 'src/a.ts')).toBe('picked')
  expect(effectiveMark(marks, 'src/gen/a.ts')).toBe('excluded')
  expect(effectiveMark(marks, 'src/gen/keep.ts')).toBe('picked')
  expect(effectiveMark(marks, 'srcs/a.ts')).toBe(null)
  expect(effectiveMark({ '': 'picked' }, 'any/file.ts')).toBe('picked')
})

test('rows show the children of open folders only, folders first', () => {
  const listing = {
    '': [file('b.ts'), folder('src', 'n'), file('a.ts'), folder('lib')],
    src: [file('src/z.ts')],
    lib: [file('lib/y.ts')],
  }
  const rows = treeRows(listing, ['src'], { src: 'picked' }, true)
  expect(rows.map(r => [r.entry.path, r.depth])).toEqual([
    ['', 0],
    ['lib', 1],
    ['src', 1],
    ['src/z.ts', 2],
    ['a.ts', 1],
    ['b.ts', 1],
  ])
  const child = rows.find(r => r.entry.path === 'src/z.ts')
  expect([child?.own, child?.effective]).toEqual([null, 'picked'])
  expect(rows.map(r => r.isOpen)).toEqual([true, false, true, false, false, false])
})

test('picking a folder does not claim what git ignores in it', () => {
  // The review leaves these out, so showing them as picked would mislead.
  // Picking the ignored folder itself does bring in what it holds.
  const ignored = (entry: Entry): Entry => ({ ...entry, isIgnored: true })
  const listing = { '': [ignored(folder('out'))], out: [ignored(file('out/a.js'))] }
  const effective = (marks: Marks) => treeRows(listing, ['out'], marks, true).map(r => r.effective)
  expect(effective({ '': 'picked' })).toEqual(['picked', null, null])
  expect(effective({ '': 'picked', out: 'picked' })).toEqual(['picked', 'picked', 'picked'])
  expect(effective({ '': 'excluded' })).toEqual(['excluded', 'excluded', 'excluded'])
})

test('an open folder that is not read yet has no rows of its own', () => {
  // The folder is read after the key press, and a draw can come in between.
  expect(treeRows({ '': [folder('src')] }, ['src'], {}, true)).toHaveLength(2)
  expect(treeRows({}, [], {}, true)).toHaveLength(1)
})

test('marks are counted for the heading', () => {
  expect(markCounts({ a: 'picked', b: 'picked', 'a/c': 'excluded' })).toEqual({ picked: 2, excluded: 1 })
})

test('a selection becomes the arguments a person could type', () => {
  expect(reviewArgs({ 'src/gen': 'excluded', src: 'picked' }, true, '/r', '/r')).toEqual({
    args: '--path src --exclude src/gen deep',
  })
  expect(args({ '': 'picked' })).toEqual({ args: '--path .' })
  // The command reads paths from the session's directory, not the root.
  expect(args({ lib: 'picked' }, '/r/src')).toEqual({ args: '--path ../lib' })
  expect(args({ 'src/a.ts': 'picked' }, '/r/src')).toEqual({ args: '--path a.ts' })
  expect(args({ src: 'picked' }, '/r/src')).toEqual({ args: '--path .' })
  expect(args({ '': 'picked' }, '/r/src/deep')).toEqual({ args: '--path ../..' })
  expect(reviewArgs({ src: 'picked' }, false, '', '/')).toEqual({ args: '--path src' })
})

test('names survive the shell quoting the command is read with', () => {
  expect(args({ 'a b': 'picked' })).toEqual({ args: "--path 'a b'" })
  expect(args({ "it's a": 'picked' })).toEqual({ args: `--path 'it'\\''s a'` })
  expect(args({ 'a$HOME;x': 'picked' })).toEqual({ args: "--path 'a$HOME;x'" })
  expect(args({ '-x': 'picked' })).toEqual({ args: '--path ./-x' })
  // Bare, the prompt box would read this as a mention of a file.
  expect(args({ '@types': 'picked' })).toEqual({ args: "--path '@types'" })
})

test('marks that change nothing are left out of the command', () => {
  expect(args({ src: 'picked', docs: 'excluded' })).toEqual({ args: '--path src' })
  expect(args({ src: 'excluded', 'src/a': 'picked' })).toEqual({ args: '--path src/a' })
  // This one repeats its grandparent, but not its parent.
  expect(args({ src: 'picked', 'src/g': 'excluded', 'src/g/k': 'picked' })).toEqual({
    args: '--path src --path src/g/k --exclude src/g',
  })
})

test('a pick inside a picked folder is always sent', () => {
  // It is how the person brings in what the folder's own pick leaves out:
  // build output, or a file git ignores.
  expect(args({ '': 'picked', 'out.log': 'picked' })).toEqual({ args: '--path . --path out.log' })
})

test('a selection that cannot be reviewed is refused in words', () => {
  const nothing = { refusal: 'Pick at least one file or folder.' }
  expect(args({})).toEqual(nothing)
  expect(args({ src: 'excluded' })).toEqual(nothing)
})

test('a name that skill text could run as a command is refused', () => {
  // Skill text can run commands written in backticks, and a control
  // character could end the line the command is on.
  expect(args({ 'a`id`': 'picked' })).toEqual({
    refusal: 'Cannot pass on the name "a`id`": it holds a backtick or a control character.',
  })
  expect('refusal' in args({ src: 'picked', 'src/a\nb': 'excluded' })).toBe(true)
  expect('refusal' in args({ 'a\u2028b': 'picked' })).toBe(true)
})

test('build folder names are read from a list over several lines', () => {
  const toml = '[path]\n# build_folders = ["no"]\nbuild_folders = [\n\t"node_modules", # "not this"\n\t\'out\',\n]\n'
  expect(parseBuildFolders(toml)).toEqual(['node_modules', 'out'])
  expect(parseBuildFolders('build_folders = []')).toEqual([])
  // Null, not empty: the next configuration layer then decides.
  expect(parseBuildFolders('[pane]\neditor = "idea"')).toBe(null)
})


const found = (name: string, kind: 'file' | 'dir', more: Partial<Found> = {}): Found => ({ name, kind, link: null, isRepository: false, ...more })

test('a folder listing becomes labeled entries', () => {
  const { entries } = folderEntries(
    [
      found('.git', 'dir'),
      found('.adversarial-review', 'dir'),
      found('build', 'dir'),
      found('dist', 'file'),
      found('mod', 'dir', { isRepository: true }),
      found('near.ts', 'file', { link: 'file' }),
      found('over', 'file', { link: 'folder' }),
      found('away', 'file', { link: 'outside' }),
      found('x.log', 'file'),
    ],
    'src',
    ['build', 'dist'],
    ['src/x.log'],
  )
  // Labeled, not hidden: `build` can hold source, and the person may pick it.
  // A file that only shares a build folder's name is not one.
  expect(entries.map(e => [e.path, e.note])).toEqual([
    ['src/build', 'build output or dependencies?'],
    ['src/mod', 'separate repository'],
    ['src/away', 'link outside the project'],
    ['src/dist', ''],
    ['src/near.ts', 'link'],
    ['src/over', 'link to a folder'],
    ['src/x.log', 'git-ignored'],
  ])
  const which = (test: (entry: Entry) => boolean) => entries.filter(test).map(e => e.path)
  expect(which(e => e.isAside)).toEqual(['src/build', 'src/mod'])
  expect(which(e => e.isFixed)).toEqual(['src/away', 'src/over'])
  expect(which(e => e.isIgnored)).toEqual(['src/x.log'])
  expect(folderEntries([found('a', 'file')], '', [], []).entries[0]?.path).toBe('a')
})

test('a very large folder is cut, and says by how much', () => {
  // Drawing thousands of rows would stall the pane.
  const many = Array.from({ length: 501 }, (_, i) => found(`f${i}`, 'file'))
  const got = folderEntries(many, '', [], [])
  expect(got.entries).toHaveLength(500)
  expect(got.hidden).toBe(1)
})

test('a pick from above stops where the review stops', () => {
  // A row that says picked and is then left out would be a false promise.
  const shown = (entry: Entry, isGit = true, above: Entry[] = []) =>
    treeRows({ '': above.length > 0 ? above : [entry], out: [entry] }, ['out'], { '': 'picked', ...(above.length > 0 ? { out: 'picked' } : {}) }, isGit).at(-1)?.effective
  expect(shown(folder('src'))).toBe('picked')
  expect(shown({ ...folder('build'), isAside: true })).toBe(null)
  expect(shown({ ...file('over'), isFixed: true })).toBe(null)
  // Git judges hidden folders; without it, or inside what it ignores, they
  // are left out.
  expect(shown(folder('.github'))).toBe('picked')
  expect(shown(folder('.github'), false)).toBe(null)
  expect(shown(file('.env'), false)).toBe('picked')
  expect(shown({ ...folder('out/.cache'), isIgnored: true }, true, [{ ...folder('out'), isIgnored: true }])).toBe(null)
})

test('marks on what is no longer there are dropped', () => {
  // The command would refuse the whole selection for one missing file.
  const marks: Marks = { '': 'picked', 'src/gone': 'excluded', 'src/gone/x': 'picked', 'src/a': 'picked', lib: 'picked' }
  expect(dropMissing(marks, 'src', ['a'])).toEqual({ '': 'picked', 'src/a': 'picked', lib: 'picked' })
  expect(dropMissing(marks, '', ['src'])).toEqual({ '': 'picked', 'src/gone': 'excluded', 'src/gone/x': 'picked', 'src/a': 'picked' })
})

test('a row shows its own mark in brackets and an inherited one without', () => {
  const rows = treeRows(
    { '': [folder('src'), file('a.ts')], src: [file('src/b.ts'), file('src/c.ts')] },
    ['src'],
    { src: 'picked', 'src/c.ts': 'excluded' },
    true,
  )
  expect(rows.map(row => rowLabel(row, 40))).toEqual([
    '[ ] whole project',
    '[+]   src/',
    ' +      b.ts',
    '[-]     c.ts',
    '[ ]   a.ts',
  ])
  expect(rowLabel(rows[3]!, 9)).toBe('[-]     …')
})

test('only the run that was asked for ends the selection', () => {
  const view = (runId: string, target: string) => ({ runId, target }) as RunView
  // Clearing on any run would lose a selection being changed while an older
  // run is looked at, or when a diff review starts.
  expect(isAwaitedRun('20260102T000000Z-a', view('20260103T000000Z-b', 'path'))).toBe(true)
  expect(isAwaitedRun('', view('20260103T000000Z-b', 'path'))).toBe(true)
  expect(isAwaitedRun('20260102T000000Z-a', view('20260102T000000Z-a', 'path'))).toBe(false)
  expect(isAwaitedRun('20260102T000000Z-a', view('20260103T000000Z-b', 'change'))).toBe(false)
  expect(isAwaitedRun(null, view('20260103T000000Z-b', 'path'))).toBe(false)
})
