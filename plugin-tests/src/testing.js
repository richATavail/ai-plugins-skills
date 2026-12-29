// What a test may ask of its surroundings: to compare, to use files, and to
// start programs. The names and the ways of calling are the common ones, so that
// a test reads like any other. `outside` is the Rust side: it takes the name of
// a request and its input as JSON, and gives JSON back.

const ask = (what, input = null) => {
  const told = JSON.parse(outside(what, JSON.stringify(input)))
  if (told.failed === undefined) return told.gave
  throw Object.assign(new Error(told.failed), { code: told.code })
}

// ---- Comparing

const show = value => {
  const seen = new Set()
  const plain = (key, one) => {
    if (one === undefined) return '[undefined]'
    if (typeof one === 'function' || typeof one === 'symbol' || typeof one === 'bigint') return String(one)
    if (one instanceof Error || one instanceof RegExp) return String(one)
    if (one instanceof Map || one instanceof Set) return [...one]
    if (typeof one === 'object' && one !== null) {
      if (seen.has(one)) return '[again]'
      seen.add(one)
    }
    return one
  }
  return typeof value === 'string' ? JSON.stringify(value) : JSON.stringify(value, plain, 2) ?? String(value)
}

const fail = (message, otherwise) => {
  if (message instanceof Error) throw message
  throw new Error(message === undefined ? otherwise : `${message}\n${otherwise}`)
}

/** Whether two values are the same through and through, also in what they are made by. */
export const isSame = (one, other) => {
  if (Object.is(one, other)) return true
  if (typeof one !== 'object' || typeof other !== 'object' || one === null || other === null) return false
  if (Object.getPrototypeOf(one) !== Object.getPrototypeOf(other)) return false
  if (Array.isArray(one) && one.length !== other.length) return false
  if (one instanceof Date) return Object.is(one.getTime(), other.getTime())
  if (one instanceof RegExp) return String(one) === String(other)
  if (one instanceof Error && (one.name !== other.name || one.message !== other.message)) return false
  if (one instanceof Map || one instanceof Set) {
    if (one.size !== other.size) return false
    const rest = [...other]
    return [...one].every(entry => {
      const at = rest.findIndex(it => isSame(entry, it))
      if (at >= 0) rest.splice(at, 1)
      return at >= 0
    })
  }
  const keys = Object.keys(one)
  return keys.length === Object.keys(other).length && keys.every(key => Object.hasOwn(other, key) && isSame(one[key], other[key]))
}

const matches = (text, pattern) => {
  if (typeof text !== 'string') throw new Error(`not a text: ${show(text)}`)
  return text.search(pattern) >= 0
}

const fits = (error, wanted, message) => {
  if (wanted === undefined || typeof wanted === 'string') return
  if (wanted instanceof RegExp) {
    if (!matches(String(error), wanted)) fail(message, `failed with ${String(error)}, which does not match ${wanted}`)
  } else if (typeof wanted === 'function' && (wanted === Error || wanted.prototype instanceof Error)) {
    if (!(error instanceof wanted)) fail(message, `failed with ${String(error)}, no ${wanted.name}`)
  } else if (typeof wanted === 'function') {
    if (wanted(error) !== true) fail(message, `failed with ${String(error)}, which is not what was wanted`)
  } else {
    for (const [key, value] of Object.entries(wanted)) {
      const is = value instanceof RegExp && typeof error[key] === 'string' ? matches(error[key], value) : isSame(error[key], value)
      if (!is) fail(message, `failed with ${key} ${show(error[key])}, wanted ${show(value)}`)
    }
  }
}

export const assert = {
  ok: (value, message) => value || fail(message, `${show(value)} does not hold`),
  equal: (is, wanted, message) => Object.is(is, wanted) || fail(message, `is     ${show(is)}\nwanted ${show(wanted)}`),
  notEqual: (is, unwanted, message) => !Object.is(is, unwanted) || fail(message, `is ${show(is)}, which it should not be`),
  deepEqual: (is, wanted, message) => isSame(is, wanted) || fail(message, `is     ${show(is)}\nwanted ${show(wanted)}`),
  match: (text, pattern, message) => matches(text, pattern) || fail(message, `${show(text)} does not match ${pattern}`),
  doesNotMatch: (text, pattern, message) => !matches(text, pattern) || fail(message, `${show(text)} matches ${pattern}`),
  rejects: async (work, wanted, message) => {
    let error
    try {
      await (typeof work === 'function' ? work() : work)
    } catch (thrown) {
      error = [thrown]
    }
    if (error === undefined) fail(message ?? (typeof wanted === 'string' ? wanted : undefined), 'did not fail')
    fits(error[0], wanted, message)
  },
}

// ---- Files

/** A path, of one or of the address of a file. */
const path = one => (one instanceof URL ? fileURLToPath(one) : String(one))

export const existsSync = one => ask('exists', path(one))
export const mkdirSync = (one, { recursive = false } = {}) => ask('make_folder', { path: path(one), recursive })
export const mkdtempSync = begin => ask('temporary', begin)
export const readFileSync = one => ask('read', path(one))
export const writeFileSync = (one, text) => ask('write', { path: path(one), text })
export const realpathSync = Object.assign(one => ask('real', path(one)), { native: one => ask('real', path(one)) })
export const copyFileSync = (from, to) => ask('copy', { from: path(from), to: path(to) })
export const unlinkSync = one => ask('remove', { path: path(one), recursive: false, force: false })
export const rmSync = (one, { recursive = false, force = false } = {}) => ask('remove', { path: path(one), recursive, force })
export const symlinkSync = (to, at) => ask('link', { to: path(to), at: path(at) })
export const statSync = one => ask('about', path(one))
export const readdirSync = (one, { withFileTypes = false } = {}) => {
  const all = ask('list', path(one))
  if (!withFileTypes) return all.map(it => it.name)
  return all.map(({ name, kind }) => ({ name, isFile: () => kind === 'file', isDirectory: () => kind === 'folder' }))
}
export const tmpdir = () => ask('temporary_folder')
export const join = (...parts) => ask('join', parts)
/** Paths as Git writes them, on Windows too. */
export const posix = { join: (...parts) => join(...parts).replaceAll('\\', '/') }
export const fileURLToPath = one => ask('path_of', String(one))

/** Reads in a database as another program would, and is not done with it until `close`. */
export const holdDatabase = (file, sql) => {
  const id = ask('hold', { path: file, sql })
  return { close: () => ask('let_go', id) }
}

// ---- Programs

const asked = (file, args, { cwd, env } = {}, input = '') => ({ argv: [file, ...args], cwd: cwd ?? null, env: env ?? null, input })

/** Runs a program to its end, and gives its exit code and what it printed. */
export const spawnSync = (file, args = [], options = {}) => {
  try {
    const { code, stdout, stderr } = ask('run', asked(file, args, options))
    return { status: code, stdout, stderr }
  } catch (error) {
    return { status: null, stdout: '', stderr: '', error }
  }
}

/** Runs a program to its end, and gives what it printed; fails if it does. */
export const execFileSync = (file, args = [], options = {}) => {
  const { status, stdout, stderr, error } = spawnSync(file, args, options)
  if (error !== undefined) throw error
  if (status !== 0) throw Object.assign(new Error(`${file} ${args.join(' ')} ended with ${status}: ${stderr}`), { status, stdout, stderr })
  return stdout
}

const waiting = new Map()
let started = 0

/** Starts a program beside the test. What it is to read is given by `stdin.end`, at once. */
export const execFile = (file, args, options, done) => {
  if (done === undefined) [options, done] = [{}, options]
  let input = ''
  const id = started++
  waiting.set(id, told => {
    if (told.failed !== undefined) done(Object.assign(new Error(told.failed), { code: told.code }), '', '')
    else if (told.gave.code === 0) done(null, told.gave.stdout, told.gave.stderr)
    else done(Object.assign(new Error(`${file} ended with ${told.gave.code}: ${told.gave.stderr}`), { code: told.gave.code }), told.gave.stdout, told.gave.stderr)
  })
  void Promise.resolve().then(() => start(id, JSON.stringify(asked(file, args, options, input))))
  return { stdin: { on: () => undefined, end: text => void (input = text ?? '') } }
}

/** Tells the one that waits for a program how that went. */
globalThis.ended = (id, told) => {
  const done = waiting.get(id)
  waiting.delete(id)
  done(JSON.parse(told))
}

// ---- What the engine lacks

globalThis.process = { env: ask('environment'), platform: ask('platform') }

/** An address of the web or of a file. */
globalThis.URL = class URL {
  constructor(text, base) {
    Object.assign(this, ask('address', { text: String(text), base: base === undefined ? null : String(base) }))
  }
  toString() {
    return this.href
  }
}

const compare = String.prototype.localeCompare
/** With `numeric`, a number in a text counts as one: F2 comes before F10. */
String.prototype.localeCompare = function (other, locale, options) {
  if (options?.numeric !== true) return compare.call(this, other)
  const parts = text => text.match(/\d+|\D+/g) ?? []
  const [ours, theirs] = [parts(String(this)), parts(String(other))]
  for (let at = 0; at < Math.min(ours.length, theirs.length); at++) {
    const areNumbers = /^\d/.test(ours[at]) && /^\d/.test(theirs[at])
    const order = areNumbers ? Number(ours[at]) - Number(theirs[at]) : compare.call(ours[at], theirs[at])
    if (order !== 0) return order
  }
  return ours.length - theirs.length
}

// ---- The tests

const tests = []
const last = []

export const test = (name, options, work) => {
  if (work === undefined) [options, work] = [{}, options]
  tests.push({ name, skip: options.skip ?? false, work })
}

/** Done once all tests of the file are over. */
export const after = work => void last.push(work)

const words = error => (error instanceof Error ? `${String(error)}\n${error.stack ?? ''}` : show(error))

/** Runs the tests one after another, and tells of each. */
globalThis.runAll = async () => {
  for (const { name, skip, work } of tests) {
    if (skip !== false) {
      tell(name, 'skipped', String(skip))
      continue
    }
    try {
      await work()
      tell(name, 'passed', '')
    } catch (error) {
      tell(name, 'failed', words(error))
    }
  }
  for (const work of last) await work()
}
