import type { Entry, Mark, Marks, Row, RunView } from '../types'
import { clip } from './summary'

// The new-review tree: what the person picks and excludes, and the command
// that says so. Pure: `register.tsx` reads the folders and draws the rows.
// The rules match those of the command, so that what the tree shows is what
// will be reviewed.

function parentOf(path: string): string {
  return path.slice(0, Math.max(0, path.lastIndexOf('/')))
}

/** `marks` with the mark on `path` moved on: unset, picked, excluded, unset. */
export function cycleMark(marks: Marks, path: string): Marks {
  const { [path]: current, ...rest } = marks
  if (current === undefined) return { ...rest, [path]: 'picked' }
  return current === 'picked' ? { ...rest, [path]: 'excluded' } : rest
}

/** The mark in force on `path`: its own, else that of the nearest folder above. */
export function effectiveMark(marks: Marks, path: string): Mark | null {
  let at = path
  for (;;) {
    const mark = marks[at]
    if (mark !== undefined) return mark
    if (at === '') return null
    at = parentOf(at)
  }
}

function nameOf(path: string): string {
  return path.slice(path.lastIndexOf('/') + 1)
}

function byKindAndName(a: Entry, b: Entry): number {
  return Number(b.isFolder) - Number(a.isFolder) || a.path.localeCompare(b.path)
}

// Whether a pick of `above` or a folder over it leaves `entry` out. These are
// the command's rules: a row must not say picked and then not be reviewed.
function stopsPick(entry: Entry, above: Entry, isGit: boolean): boolean {
  if (entry.isAside || entry.isFixed) return true
  if (entry.isIgnored && !above.isIgnored) return true
  // Git says which hidden folders belong to a project; without it, or inside
  // a folder it ignores, none are taken to.
  const isHidden = entry.isFolder && nameOf(entry.path).startsWith('.')
  return isHidden && (!isGit || above.isIgnored)
}

/**
 * The tree's rows from top to bottom, starting with the root, which is always
 * open. `listing` holds the entries of each folder read so far; an open folder
 * that is not in it shows no children yet. `isGit` says whether the root is a
 * git repository.
 */
export function treeRows(
  listing: Record<string, Entry[]>,
  open: string[],
  marks: Marks,
  isGit: boolean,
): Row[] {
  const rows: Row[] = []
  const add = (entry: Entry, depth: number, above: Entry, inherited: Mark | null) => {
    const { path } = entry
    const isOpen = path === '' || (entry.isFolder && open.includes(path))
    const own = marks[path] ?? null
    const isStopped = inherited === 'picked' && stopsPick(entry, above, isGit)
    const effective = own ?? (isStopped ? null : inherited)
    rows.push({ entry, depth, isOpen, own, effective })
    if (!isOpen) return
    for (const child of [...(listing[path] ?? [])].sort(byKindAndName)) add(child, depth + 1, entry, effective)
  }
  const top: Entry = { path: '', isFolder: true, note: '', isIgnored: false, isAside: false, isFixed: false }
  add(top, 0, top, null)
  return rows
}

/** `marks` without those in `folder` on names that are not among its `names`. */
export function dropMissing(marks: Marks, folder: string, names: string[]): Marks {
  const prefix = folder === '' ? '' : `${folder}/`
  const isThere = (path: string) => {
    if (path === '' || path === folder || !path.startsWith(prefix)) return true
    return names.includes(path.slice(prefix.length).split('/')[0] ?? '')
  }
  return Object.fromEntries(Object.entries(marks).filter(([path]) => isThere(path)))
}

/** How many paths are picked and how many excluded, for the tree's heading. */
export function markCounts(marks: Marks): { picked: number; excluded: number } {
  const all = Object.values(marks)
  const picked = all.filter(mark => mark === 'picked').length
  return { picked, excluded: all.length - picked }
}

// The command reads its paths from the session's directory, which may be
// below the root.
function fromDirectory(root: string, path: string, cwd: string): string {
  const split = (whole: string) => whole.split('/').filter(part => part !== '')
  const to = split(`${root}/${path}`)
  const from = split(cwd)
  let shared = 0
  while (shared < to.length && shared < from.length && to[shared] === from[shared]) shared += 1
  return [...from.slice(shared).map(() => '..'), ...to.slice(shared)].join('/') || '.'
}

// Everything but plain names is quoted. That includes `@`, which at the start
// of a word in the prompt box mentions a file.
function quote(path: string): string {
  const safe = path.startsWith('-') ? `./${path}` : path
  return /^[A-Za-z0-9._/+=:,-]+$/.test(safe) ? safe : `'${safe.replaceAll("'", `'\\''`)}'`
}

/**
 * The arguments of `/adversarial-review` for a selection, or why there is
 * none. `root` is the tree's root and `cwd` the session's directory, both
 * absolute. An exclusion of something that was never picked is left out. Every
 * pick is sent, even inside a picked folder: that is how the person brings in
 * what the folder's own pick would leave out.
 *
 * @example
 * reviewArgs({ src: 'picked', 'src/gen': 'excluded' }, true, '/r', '/r')
 * // { args: '--path src --exclude src/gen deep' }
 */
export function reviewArgs(
  marks: Marks,
  deep: boolean,
  root: string,
  cwd: string,
): { args: string } | { refusal: string } {
  const above = (path: string) => (path === '' ? null : effectiveMark(marks, parentOf(path)))
  const paths = Object.keys(marks).sort()
  const picked = paths.filter(path => marks[path] === 'picked')
  const excluded = paths.filter(path => marks[path] === 'excluded' && above(path) === 'picked')
  if (picked.length === 0) return { refusal: 'Pick at least one file or folder.' }
  // Skill text can run a command written in backticks, and the arguments
  // become part of that text. A line break would end it.
  const unsafe = [...picked, ...excluded].find(path => /[`\p{Cc}\u2028\u2029]/u.test(path))
  if (unsafe !== undefined) {
    return {
      refusal: `Cannot pass on the name ${JSON.stringify(unsafe)}: it holds a backtick or a control character.`,
    }
  }
  const flags = (flag: string, list: string[]) => list.map(path => `${flag} ${quote(fromDirectory(root, path, cwd))}`)
  return { args: [...flags('--path', picked), ...flags('--exclude', excluded), ...(deep ? ['deep'] : [])].join(' ') }
}

/**
 * The `build_folders` names in a configuration file's text, or null where it
 * does not set them, so that the next layer decides.
 */
export function parseBuildFolders(toml: string): string[] | null {
  const list = /^\s*build_folders\s*=\s*\[([^\]]*)\]/m.exec(toml)?.[1]
  if (list === undefined) return null
  const names: string[] = []
  // A comment is matched first, so that a name quoted in it is passed over.
  for (const m of list.matchAll(/#[^\n]*|"([^"\n]*)"|'([^'\n]*)'/g)) {
    const name = m[1] ?? m[2]
    if (name !== undefined) names.push(name)
  }
  return names
}

/** Whether `view` is the review of existing code that was being waited for. */
export function isAwaitedRun(newestBefore: string | null, view: RunView): boolean {
  // Run ids start with a UTC timestamp, so a later run sorts after.
  return newestBefore !== null && view.target === 'path' && view.runId > newestBefore
}

// Folders no one would review, which the command passes over too.
const NEVER_SHOWN = ['.git', '.adversarial-review']

// Rows drawn for one folder; thousands would stall the pane.
const FOLDER_LIMIT = 500

/** One name in a folder, as the disk has it. */
export type Found = {
  name: string
  kind: 'file' | 'dir' | 'other'
  // For a link, what it leads to; null for anything else.
  link: 'file' | 'folder' | 'outside' | null
  // Whether it is a folder holding a git repository of its own.
  isRepository: boolean
}

const LINK_NOTES = { file: 'link', folder: 'link to a folder', outside: 'link outside the project' }

/**
 * The tree entries of one folder, from what is in it, and how many were cut.
 * `buildFolders` names likely build and dependency folders, and `ignored`
 * holds the paths git ignores. Both are labeled and kept.
 */
export function folderEntries(
  found: readonly Found[],
  folder: string,
  buildFolders: string[],
  ignored: string[],
): { entries: Entry[]; hidden: number } {
  const entries = found
    .filter(({ name }) => !NEVER_SHOWN.includes(name))
    .map(({ name, kind, link, isRepository }): Entry => {
      const path = folder === '' ? name : `${folder}/${name}`
      const isFolder = kind === 'dir'
      const isBuild = isFolder && buildFolders.includes(name)
      const isIgnored = ignored.includes(path)
      const notes = [
        ...(isBuild ? ['build output or dependencies?'] : []),
        ...(isRepository ? ['separate repository'] : []),
        ...(isIgnored ? ['git-ignored'] : []),
        ...(link === null ? [] : [LINK_NOTES[link]]),
      ]
      return {
        path,
        isFolder,
        note: notes.join('; '),
        isIgnored,
        isAside: isBuild || isRepository,
        isFixed: link === 'folder' || link === 'outside',
      }
    })
    .sort(byKindAndName)
  return { entries: entries.slice(0, FOLDER_LIMIT), hidden: Math.max(0, entries.length - FOLDER_LIMIT) }
}

/**
 * A row's text, cut to `width` cells. Brackets hold the row's own mark; a mark
 * without them comes from a folder above.
 */
export function rowLabel(row: Row, width: number): string {
  const { path, isFolder } = row.entry
  const sign = row.effective === null ? ' ' : row.effective === 'picked' ? '+' : '-'
  const mark = row.own === null && row.effective !== null ? ` ${sign} ` : `[${sign}]`
  const name = path === '' ? 'whole project' : `${nameOf(path)}${isFolder ? '/' : ''}`
  return clip(`${mark} ${'  '.repeat(row.depth)}${name}`, width)
}
