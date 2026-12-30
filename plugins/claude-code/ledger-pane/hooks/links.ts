/**
 * The links in a text: `[words](target)` and addresses. The ledger's program
 * reads them for its view, by the same cases (`contract/ledger-pane/links`); it
 * also finds the files that stand in a text by themselves, which takes the disk.
 *
 * A text may be anybody's, so a link is one only where it leads to a web page
 * or to what may be a file; and where its words read like another address than
 * its own, that is shown too.
 */

/** Where a link leads: to a web page by its address, or to a file by its name, maybe with a line. */
export type Goal = { kind: 'web' | 'file'; target: string }

/** A link in a text: what is shown of it, where it leads and where it stands. */
type Link = { words: string; goal: Goal; start: number; end: number }

/** The most characters that the words of a link are looked for in. */
const LONGEST = 500

/** The most that its target has. Without an end to it, a text of many beginnings would take ever longer. */
const LONGEST_TARGET = 2048

/** How deep brackets may lie within each other. */
const DEEPEST = 16

/** What is not seen in a text, or orders it otherwise. */
const HIDDEN = /[\p{Cc}\p{Cf}\u2028\u2029]/u

/** What no address may hold: white space, and what is not seen. */
const UNFIT = /[\s\p{Cc}\p{Cf}]/u

const parsed = (address: string): URL | null => {
  try {
    return new URL(address)
  } catch {
    return null
  }
}

/** Whether text is an `http` or `https` address that leads to the host it reads as leading to. */
const isPlainWeb = (address: string): boolean => {
  const authority = /^https?:\/\/([^/?#]*)/i.exec(address)?.[1] ?? ''

  return authority !== '' && !authority.includes('@') && !address.includes('\\') && !UNFIT.test(address) && (parsed(address)?.hostname ?? '') !== ''
}

/** A host in other letters than ours is spelled out, since some look like ours. */
const shownAddress = (address: string): string => (/^[\x20-\x7e]*$/.test(address) ? address : (parsed(address)?.href ?? address))

const decoded = (target: string): string => {
  try {
    return decodeURIComponent(target)
  } catch {
    return target
  }
}

/** Whether a name is written as a path or a file's name is, without its line. */
const isLikePath = (name: string): boolean => {
  const colon = name.indexOf(':', /^[A-Za-z]:/.test(name) ? 2 : 0)
  const hash = name.indexOf('#')
  const path = hash >= 0 ? name.slice(0, hash) : colon >= 0 ? name.slice(0, colon) : name
  const dot = path.lastIndexOf('.')
  const ending = path.slice(dot + 1)

  return path.includes('/') || (dot >= 0 && /^[\p{Alphabetic}\p{N}]+$/u.test(ending) && /\p{Alphabetic}/u.test(ending))
}

/** The path that a target names with `file://` or without; null where it is of another computer. */
const pathOf = (target: string, isWhole: boolean): string | null => {
  if (!isWhole) return decoded(target)
  const path = target.slice('file://'.length)
  if (!path.startsWith('/')) return null

  return decoded(/^\/[A-Za-z]:/.test(path) ? path.slice(1) : path)
}

/** Where a target leads that a link is written with, or null where that is neither a web page nor written as a file is. */
const goalOf = (target: string): Goal | null => {
  const mark = target.indexOf('://')
  const scheme = mark < 0 ? null : target.slice(0, mark).toLowerCase()
  if (scheme !== null && scheme !== 'file') return isPlainWeb(target) ? { kind: 'web', target } : null
  const path = pathOf(target, scheme === 'file')
  // Not what is unseen, nor what would be taken for an address later.
  if (path === null || HIDDEN.test(path) || path.includes('://') || path.startsWith('#')) return null
  // `mailto:` and its like: what is no path before a colon, and no line after it.
  if (/^[^:./\\]{2,}:(?!\d)/u.test(path)) return null

  return isLikePath(path) ? { kind: 'file', target: path } : null
}

/** The parts of a text between backticks, in which brackets are what they are. */
const codeIn = (text: string): [number, number][] => {
  const ticks = [...text.matchAll(/`+/g)].map(one => ({ start: one.index, long: one[0].length }))
  // The next run of the same length, for each: gone through from the end.
  const next: (number | undefined)[] = []
  const last = new Map<number, number>()
  for (let at = ticks.length - 1; at >= 0; at -= 1) {
    const long = ticks[at]?.long ?? 0
    next[at] = last.get(long)
    last.set(long, at)
  }
  const found: [number, number][] = []
  for (let at = 0; at < ticks.length; at += 1) {
    const end = next[at]
    const [from, to] = [ticks[at], end === undefined ? undefined : ticks[end]]
    if (end === undefined || from === undefined || to === undefined) continue
    found.push([from.start, to.start + to.long])
    at = end
  }

  return found
}

/** The place behind a character: two on for one that takes two units. */
const after = (text: string, at: number): number => at + ((text.codePointAt(at) ?? 0) > 0xffff ? 2 : 1)

/** Where the bracket ends that stands at a place; it may have others in it. -1 where it does not. */
const closed = (text: string, from: number): number => {
  let depth = 0
  for (let at = from, count = 0; at < text.length && count < LONGEST; at = after(text, at), count += 1) {
    const sign = text[at]
    if (sign === '[') depth += 1
    if (sign === ']') depth -= 1
    if (depth === 0) return at
    if (depth >= DEEPEST) return -1
  }

  return -1
}

/** Where the target ends that begins at a place: at a bracket or a space; -1 where that is not found. */
const targetEnd = (text: string, from: number): number => {
  const isPointed = text[from] === '<'
  let depth = 0
  for (let at = isPointed ? from + 1 : from, count = 0; at < text.length && count < LONGEST_TARGET; at = after(text, at), count += 1) {
    const sign = text[at] ?? ''
    if (isPointed) {
      if (sign === '>') return at
      if (sign === '<' || sign === '\n') return -1
      continue
    }
    if (sign === '(') depth += 1
    if (sign === ')') depth -= 1
    if (depth < 0 || depth > DEEPEST || sign <= ' ' || (sign > '~' && /\s/.test(sign))) return at
  }

  return -1
}

/** What may stand between a target and the end of its link: a title, which is not shown. */
const REST = /\s*(?:"[^"]*"\s*)?\)/y

/** The link that stands at a place as `[words](target)`, and where it ends. */
const written = (text: string, from: number): { words: string; target: string; end: number } | null => {
  const close = closed(text, from)
  if (close < 0 || text[close + 1] !== '(') return null
  const words = text.slice(from + 1, close)
  const start = close + 2
  const end = targetEnd(text, start)
  if (end < 0) return null
  const isPointed = text[start] === '<'
  const target = text.slice(isPointed ? start + 1 : start, end)
  REST.lastIndex = isPointed ? end + 1 : end
  if (target === '' || words.includes('\n\n') || !REST.test(text)) return null

  return { words, target, end: REST.lastIndex }
}

/** An address, up to what may not be in one. */
const ADDRESS = /https?:\/\/[^\s<>"`“”‘’«»…│]{0,2048}(?=[\s<>"`“”‘’«»…│]|$)/iuy

/** The address that stands at a place, without the marks of its sentence, or null. */
const addressAt = (text: string, from: number): string | null => {
  ADDRESS.lastIndex = from
  const whole = ADDRESS.exec(text)?.[0]
  // Longer than any: there is no end to be found.
  if (whole === undefined) return null
  // How many more there are of each closing bracket than of its opening one.
  const more = new Map([')', ']', '}'].map(close => [close, 0]))
  const opens = new Map([['(', ')'], ['[', ']'], ['{', '}']])
  for (const sign of whole) {
    const close = opens.get(sign)
    if (close !== undefined) more.set(close, (more.get(close) ?? 0) - 1)
    else if (more.has(sign)) more.set(sign, (more.get(sign) ?? 0) + 1)
  }
  let end = whole.length
  for (; end > 0; end -= 1) {
    const last = whole[end - 1] ?? ''
    const left = more.get(last)
    if (left === undefined ? !".,:;!?'*_|".includes(last) : left <= 0) break
    if (left !== undefined) more.set(last, left - 1)
  }
  const found = whole.slice(0, end)

  return isPlainWeb(found) ? found : null
}

/** The hosts that words read like, as those of `see:example.com/a` do. What is not seen in them does not count. */
const hostsIn = (words: string): string[] =>
  words
    .replace(/[\p{Cc}\p{Cf}\p{Mn}\p{Me}\u2028\u2029]/gu, '')
    .replace(/[․﹒。．｡]/gu, '.')
    .split(/[^\p{Alphabetic}\p{N}.\-/?#]/u)
    .flatMap(word => {
      const first = word.search(/[\p{Alphabetic}\p{N}]/u)
      const host = first < 0 ? '' : (word.slice(first).split(/[/?#]/)[0] ?? '').toLowerCase().replace(/[.-]+$/, '')
      const isHost = /^(?:[\p{Alphabetic}\p{N}-]+\.)+\p{Alphabetic}{2,}$/u.test(host) || /^\d+(?:\.\d+){3}$/.test(host)

      return isHost ? [host.replace(/^www\./, '')] : []
    })

/** What is shown of a link: its words, and where it leads if they read like an address of another place. */
const told = (given: string, { kind, target }: Goal): string => {
  const words = given.replace(/\s+/g, ' ').trim()
  if (words === '') return kind === 'web' ? shownAddress(target) : target
  if (kind === 'file') return /:\/\/|www\./.test(words) ? `${words} (${target})` : words
  const host = parsed(target)?.hostname ?? ''

  return hostsIn(words).some(said => said !== host.replace(/^www\./, '')) ? `${words} (${host})` : words
}

/** The links of a text, in their order. */
const linksIn = (text: string): Link[] => {
  const code = codeIn(text)
  const found: Link[] = []
  let next = 0
  let nextCode = 0
  for (const { index: at, 0: begins } of text.matchAll(/\[|https?:\/\//gi)) {
    if (at < next) continue
    // The character before, whole.
    const last = text[at - 1] ?? ''
    if (/[a-z0-9]/i.test(last) || (last > '~' && /[\p{Alphabetic}\p{N}]$/u.test(text.slice(Math.max(0, at - 2), at)))) continue
    if (begins !== '[') {
      const address = addressAt(text, at)
      if (address === null) continue
      next = at + address.length
      found.push({ words: shownAddress(address), goal: { kind: 'web', target: address }, start: at, end: next })
      continue
    }
    while ((code[nextCode]?.[1] ?? Infinity) <= at) nextCode += 1
    if (['\\', ']', ')'].includes(last) || (code[nextCode]?.[0] ?? Infinity) <= at) continue
    const one = written(text, at)
    const goal = one === null ? null : goalOf(one.target)
    if (one === null || goal === null) continue
    next = one.end
    // The mark of a picture, which is a link here.
    found.push({ words: told(one.words, goal), goal, start: last === '!' ? at - 1 : at, end: next })
  }

  return found
}

/** A text with each link by its words alone. */
export const labels = (text: string): string => {
  let shown = ''
  let from = 0
  for (const link of linksIn(text)) {
    shown += text.slice(from, link.start) + link.words
    from = link.end
  }

  return shown + text.slice(from)
}

/** Where the links of some texts lead, each target once, with what the first is shown by. */
export const goalsOf = (texts: readonly string[]): { words: string; goal: Goal }[] => {
  const found: { words: string; goal: Goal }[] = []
  for (const { words, goal } of texts.flatMap(linksIn)) {
    if (!found.some(one => one.goal.kind === goal.kind && one.goal.target === goal.target)) found.push({ words, goal })
  }

  return found
}
