/**
 * How a folder is named. Claude Code names one on Windows `C:\work\app`, git
 * and the plugin's program `C:/work/app`. The pane compares and joins paths, so
 * it keeps the second way for all of them, on every system.
 */

/** A path of Windows' own as git writes it: `C:/work`, or `//server/share` for a shared folder. */
export const windowsPath = (path: string): string => {
  // The long form, which following links gives.
  const plain = (path.startsWith('\\\\?\\UNC\\') ? `\\\\${path.slice(8)}` : path.replace(/^\\\\\?\\/, ''))
    .replaceAll('\\', '/')
    .replace(/(?<=.)\/+$/, '')
  // A drive's top is the one folder whose path ends in a slash.
  const whole = /^[a-z]:$/i.test(plain) ? `${plain}/` : plain

  // The same drive is given in either case.
  return whole.replace(/^[a-z](?=:)/, drive => drive.toUpperCase())
}

/** Whether a path in the way kept here is one of Windows': `C:/work` or `//server/share`. */
const isOfWindows = (path: string): boolean => /^(?:[A-Z]:|\/\/)/.test(path)

/** A folder as others are joined to it, without a slash at its end: `''` for `/`, `C:` for a drive's top. */
export const rootOf = (folder: string): string => folder.replace(/\/$/, '')

/** The folder itself, from how {@link rootOf} has it. */
export const folderAt = (root: string): string => (root === '' || /^[A-Z]:$/.test(root) ? `${root}/` : root)

/** A folder and each one above it, as {@link rootOf} has them. A shared folder's own name is its top. */
export const rootsAbove = (folder: string): string[] => {
  const top = /^(?:\/\/[^/]+\/[^/]+|[A-Z]:|)/.exec(folder)?.[0] ?? ''
  const roots: string[] = []
  for (let at = rootOf(folder); at.length > top.length; at = at.slice(0, at.lastIndexOf('/'))) roots.push(at)

  return [...roots, top]
}

/** Whether two names or paths are the same one. Windows takes either letter case. */
const isSame = (onWindows: boolean, a: string | undefined, b: string | undefined): boolean =>
  a === b || (onWindows && a?.toLowerCase() === b?.toLowerCase())

/** The parts of a path, or null when `..` climbs above its start. */
const partsOf = (path: string): string[] | null => {
  const parts: string[] = []
  for (const part of path.split('/')) {
    if (part === '' || part === '.') continue
    if (part !== '..') parts.push(part)
    else if (parts.pop() === undefined) return null
  }

  return parts
}

/** Where `folder` lies from `root`, `''` for the root itself, or null when it lies elsewhere. */
export const placeIn = (root: string, folder: string): string | null => {
  const [above, below] = [partsOf(root), partsOf(folder)]
  if (above === null || below === null || isOfWindows(root) !== isOfWindows(folder)) return null
  if (above.some((part, at) => !isSame(isOfWindows(root), part, below[at]))) return null

  return below.slice(above.length).join('/')
}

/** The way from `cwd` to `path`, both whole; a dot for the same folder. */
export const wayFrom = (cwd: string, path: string): string => {
  const parts = (whole: string) => whole.split('/').filter(part => part !== '')
  const [to, from] = [parts(path), parts(cwd)]
  let shared = 0
  while (shared < to.length && shared < from.length && isSame(isOfWindows(cwd), to[shared], from[shared])) shared += 1

  return [...from.slice(shared).map(() => '..'), ...to.slice(shared)].join('/') || '.'
}

/**
 * The whole path of a finding's file, or null when it is empty or leads outside
 * `root`. A finding is model output, so its path is untrusted: this is the only
 * route from one to a file the pane reads. On Windows even to look at a name
 * such as `\\server\x` would tell that computer who asks.
 */
export const resolveInside = (root: string, file: string): string | null => {
  const onWindows = isOfWindows(root)
  if (file === '' || file.includes('\0') || !(onWindows || root.startsWith('/'))) return null
  const given = onWindows ? windowsPath(file) : file
  const isWhole = onWindows ? /^(?:[A-Z]:)?\//.test(given) : given.startsWith('/')
  const place = placeIn(root, isWhole ? given : `${root}/${given}`)
  // After a colon Windows takes a name for something other than a file.
  if (place === null || place === '' || (onWindows && place.includes(':'))) return null

  return `${rootOf(root)}/${place}`
}
