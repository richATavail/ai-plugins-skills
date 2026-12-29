import { expect, mock, test } from 'claude-code/testing'
import type { Engine } from 'claude-code/testing'
import type { On } from 'claude-code'

import { terminalWords } from './terminal.ts'

/**
 * The new-review screens, drawn and pressed as a person would, over a
 * project held in memory. What the marks mean and how the command is spelled
 * are tested in `tree.test.ts`.
 */

const ROOT = '/work/repo'
const REVIEW = 'adversarial-review:adversarial-review'
const POLL_MS = 2000
const OLD_RUN = '20260101T000000Z-aaa'
const NEW_RUN = '20260102T000000Z-bbb'

/** The project, and what the pane did to the session. */
type World = {
  // File texts by path from the root of the disk; folders follow from them.
  files: Record<string, string>
  // Folders whose listing fails.
  locked: string[]
  isGit: boolean
  // Where the session started.
  cwd: string
  // Set when the folder the shell is in was deleted, as a removed worktree is:
  // nothing starts there, and that is where the host starts what names none.
  isFolderGone: boolean
  // Links by path, and what each leads to.
  links: Record<string, string>
  // What git names as the repository's root.
  top: string
  draft: string
  // Why the prompt box takes no text, when it does not.
  busy: boolean
  // Set when the command cannot be run.
  isRefused: boolean
  // Set when a command waits for the chat's turn to end.
  isAtWork: boolean
  // How often the review was asked for, refused or not.
  asked: number
  ran: string[]
  machine: { sysname: string; machine: string }
  env: Record<string, string>
  // The main checkout, where the session is in a linked worktree, and whether
  // that is a bare repository after all.
  main?: string
  isBare?: boolean
  // The tools given to Claude.
  tools: string[]
  // What the review's program was asked, and how it answers.
  asks: { path: string; job: string; given: unknown }[]
  // How long each may take.
  limits: unknown[]
  // How often it was asked where the reviews are, which is not among those.
  located: number
  answer: (job: string) => unknown
  filled: string[]
  toasts: string[]
  // The person's prompts so far.
  said: string[]
  // The ID that the next agent to be started gets.
  nextAgent: string
  // What the status line reads; undefined for nothing.
  status: string | undefined
  // When a file last changed; 0 where the disk does not say.
  changed: (path: string) => number
}

const project = (part: Partial<World> = {}): World => ({
  files: {
    [`${ROOT}/src/a.ts`]: '',
    [`${ROOT}/src/gen/g.ts`]: '',
    [`${ROOT}/node_modules/m.js`]: '',
    [`${ROOT}/out.log`]: '',
    [`${ROOT}/.git/HEAD`]: '',
  },
  locked: [],
  isGit: true,
  cwd: ROOT,
  isFolderGone: false,
  links: {},
  top: `${ROOT}\n`,
  draft: '',
  busy: false,
  isRefused: false,
  isAtWork: false,
  asked: 0,
  ran: [],
  machine: { sysname: 'Darwin', machine: 'arm64' },
  env: { HOME: '/home/pat' },
  tools: [],
  asks: [],
  limits: [],
  located: 0,
  answer: () => ({}),
  filled: [],
  toasts: [],
  said: [],
  nextAgent: 'a0',
  status: undefined,
  changed: () => 0,
  ...part,
})

const run = (id: string, state: string, target = 'path'): Record<string, string> => ({
  [`${ROOT}/.adversarial-review/${id}/run.json`]: JSON.stringify({ run_id: id, state, target, review: 'blind' }),
  [`${ROOT}/.adversarial-review/${id}/findings.jsonl`]: '',
  [`${ROOT}/.adversarial-review/${id}/checks.jsonl`]: '',
  [`${ROOT}/.adversarial-review/current`]: `${id}\n`,
})

/**
 * A path as the world's files have it. The test kit makes one whole by the
 * system it runs on: on a Mac it takes `C:/work` for a name in its own folder,
 * and on Windows it gives `/work` a drive and turns the slashes.
 */
const asGiven = (path: string, world: World): string => {
  const plain = path.replace(/^\/.*\/(?=[A-Za-z]:[\\/])/, '').replaceAll('\\', '/')
  return world.cwd.startsWith('/') ? plain.replace(/^[A-Za-z]:(?=\/)/, '') : plain
}

/** Stands in the disk, git, the prompt box and the commands. */
function stand(on: On, world: World) {
  const clock = mock.clock(on)
  mock.env(on, world.env)
  on('session.machine', () => ({ value: { ...world.machine, release: '1', packageManagers: [], runtimes: [] } }))
  on('tool.register', (_$, e) => {
    world.tools.push(`${e.name}${e.isDeferred === true ? ', when needed' : ''}`)
    return { value: { tool: `mcp__adversarial-review__${e.name}` } }
  })
  // Claude Code gives the real path in the system's own form.
  const realPath = (path: string) => (world.cwd.startsWith('/') ? path.replace('/link/', '/work/') : path.replaceAll('/', '\\'))
  const under = (folder: string) => Object.keys(world.files).filter(path => path.startsWith(`${folder}/`))
  on('session.start', (_$, e) => ({ cwd: e.cwd }))
  on('session.id', () => ({ value: 'chat-1' }))
  on('session.surfaces', () => ({ value: [] }))
  on('session.messages', () => ({ value: world.said.map(text => ({ role: 'user' as const, text, toolUses: [] })) }))
  on('turn.start', (_$, e) => ({ turnId: e.turnId }))
  on('ui.log', () => ({ value: undefined }))
  on('agent.spawn', () => ({ model: 'claude-opus-5-6', agentId: world.nextAgent }))
  on('session.root', () => ({ value: world.cwd }))
  // A shell's `cd` has gone elsewhere since.
  on('session.cwd', () => ({ value: '/elsewhere' }))
  on('command.register', () => ({ value: { command: 'review-pane' } }))
  on('command.run', { command: REVIEW }, (_$, e) => {
    world.asked += 1
    if (world.isRefused) throw new Error('unknown command')
    world.ran.push(e.args)
    return world.isAtWork ? new Promise<never>(() => {}) : {}
  })
  on('ui.open', () => ({ value: { isPlaced: true } }))
  on('ui.focus', { plugin: '*' }, () => ({}))
  on('ui.status', (_$, e) => {
    world.status = e.text
    return { value: undefined }
  })
  on('ui.toast', (_$, e) => {
    world.toasts.push(e.text)
    return { value: undefined }
  })
  on('prompt.read', () => ({ value: { text: world.draft, cursor: 0 } }))
  on('prompt.fill', (_$, e) => {
    if (world.busy) return { isFilled: false, refusal: 'dialog' }
    world.filled.push(e.text)
    return { isFilled: true }
  })
  on('fs.exists', (_$, e) => ({ value: asGiven(e.path, world) in world.files || under(asGiven(e.path, world)).length > 0 }))
  on('fs.stat', (_$, e) => {
    const path = asGiven(e.path, world)
    return { value: { kind: 'dir', size: 0, mtimeMs: 0, isLink: false, realPath: realPath(world.links[path] ?? path) } }
  })
  on('fs.read', (_$, e) => {
    // The shipped configuration, wherever the test kit keeps the plugin.
    if (asGiven(e.path, world).endsWith('/skills/adversarial-review/config.toml')) {
      return { value: '[path]\nbuild_folders = ["node_modules"]\n' }
    }
    if (e.path.endsWith('/.claude-plugin/plugin.json')) return { value: '{"version":"1.2.3"}' }
    const text = world.files[asGiven(e.path, world)]
    return text === undefined ? { deny: `ENOENT ${e.path}` } : { value: text }
  })
  on('fs.list', (_$, e) => {
    const folder = asGiven(e.path ?? world.cwd, world)
    if (world.locked.includes(folder)) return { deny: 'EACCES' }
    const kinds = new Map<string, 'file' | 'dir'>()
    for (const path of under(folder)) {
      const [name = '', ...rest] = path.slice(folder.length + 1).split('/')
      kinds.set(name, rest.length > 0 ? 'dir' : 'file')
    }
    return { value: [...kinds].map(([name, kind]) => ({ name, kind, size: 0, mtimeMs: world.changed(`${folder}/${name}`), isLink: `${folder}/${name}` in world.links })) }
  })
  on('process.run', (_$, e) => {
    const said = (exitCode: number, stdout = '') => ({
      value: { exitCode, stdout, stderr: '', isStdoutTruncated: false, isStderrTruncated: false },
    })
    const [program = '', ...words] = e.argv
    if (world.isFolderGone && e.init?.cwd === undefined) return { deny: `ENOENT: no such file or directory, posix_spawn '${program}'` }
    if (program.includes('/programs/')) {
      const job = words.join(' ')
      if (job === 'plugin where') {
        world.located += 1
        return said(0, JSON.stringify(world.answer(job)))
      }
      world.limits.push(e.init?.timeoutMs)
      world.asks.push({ path: program.slice(program.lastIndexOf('programs/')), job, given: JSON.parse(e.init?.stdin ?? '') })
      try {
        return said(0, JSON.stringify(world.answer(job)))
      } catch (error) {
        return { value: { ...said(1).value, stderr: `${(error as Error).message}\n` } }
      }
    }
    if (program !== 'git' || !world.isGit) return said(128)
    const main = world.main
    if (main !== undefined && e.argv.includes('--git-common-dir')) return said(0, `${main}/.git/worktrees/w\n${main}/.git\n`)
    if (main !== undefined && e.argv.includes('--show-toplevel') && e.argv.includes(main)) return said(0, `${world.isBare === true ? '/elsewhere' : main}\n`)
    if (e.argv.includes('--show-toplevel')) return said(0, world.top)
    const ignored = (e.init?.stdin ?? '').split('\0').filter(path => path.endsWith('.log'))
    return ignored.length > 0 ? said(0, `${ignored.join('\0')}\0`) : said(1)
  })
  return clock
}

/** Starts the session, types /review-pane, and shows the pane. */
async function open($: Engine, cwd = ROOT) {
  await $.session.start({ cwd, surface: 'terminal', isInteractive: true })
  await $.command.run({
    command: 'review-pane',
    args: '',
    origin: { kind: 'composer' },
    presentation: { isFullscreen: false, columns: 80 },
  })
  return $.ui.mount({
    plugin: 'adversarial-review',
    component: 'Pane',
    requestId: 'adversarial-review',
    surface: 'terminal',
    props: {
      title: 'Adversarial review',
      isFocused: true,
      bodyColumns: 80,
      placement: 'dock',
      scroll: { offset: 0, bodyRows: 30 },
      view: {},
    },
  })
}

type Pane = Awaited<ReturnType<typeof open>>

const labels = async (ui: Pane) => (await ui.findAll({ type: 'Button' })).map(found => found.text)
/** Whether some line of the pane reads `text`, however its pieces are drawn. */
const shows = async (ui: Pane, text: string) => (await ui.findAll({ type: 'Text' })).some(found => found.text.includes(text))
const EXISTING = 'files and folders, as they stand'
const CHANGES = 'changes: a branch, or uncommitted work'

/** Opens the tree and picks src, less src/gen. */
async function choose(ui: Pane) {
  await ui.press({ key: EXISTING })
  await ui.press({ key: 'mark:src' })
  await ui.press({ key: 'open:src' })
  await ui.press({ key: 'mark:src/gen' })
  await ui.press({ key: 'mark:src/gen' })
}

test('with no runs the pane offers a review, and changes go to the plain command', async ($, on) => {
  // An empty pane that only names commands was a dead end.
  const world = project()
  stand(on, world)
  const ui = await open($)
  expect(await shows(ui, 'New review')).toBe(true)
  await ui.press({ key: CHANGES })
  expect(world.ran).toEqual([''])
})

test('files are picked, excluded and sent as the command a person could type', async ($, on) => {
  const world = project()
  stand(on, world)
  const ui = await open($)
  await choose(ui)
  expect(await shows(ui, 'build output or dependencies?')).toBe(true)
  // In parentheses, or it reads on from the button before it.
  expect(await shows(ui, '(git-ignored)')).toBe(true)
  expect((await labels(ui)).some(label => label.includes('.git/'))).toBe(false)
  await ui.press({ key: 'deep off' })
  await ui.press({ key: 'start' })
  expect(world.ran).toEqual(['--path src --exclude src/gen deep'])
})

test('nothing is sent without a pick', async ($, on) => {
  const world = project()
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: EXISTING })
  await ui.press({ key: 'start' })
  await ui.press({ key: 'edit command' })
  expect([world.ran, world.filled]).toEqual([[], []])
  expect(await shows(ui, 'Pick at least one file or folder.')).toBe(true)
})

test('the command goes to an empty prompt box, and a draft is left alone', async ($, on) => {
  const world = project({ draft: 'half a thought' })
  stand(on, world)
  const ui = await open($)
  await choose(ui)
  await ui.press({ key: 'edit command' })
  expect(world.filled).toEqual([])
  expect(await shows(ui, 'Your prompt has a draft; send or clear it first.')).toBe(true)
  world.draft = ''
  world.busy = true
  await ui.press({ key: 'edit command' })
  expect(await shows(ui, 'The prompt box is busy; try again.')).toBe(true)
  world.busy = false
  await ui.press({ key: 'edit command' })
  expect(world.filled).toEqual([`/${REVIEW} --path src --exclude src/gen`])
})

test('the selection stays until its own run appears', async ($, on) => {
  // "Change the selection" in the conversation sends the person back here.
  const world = project({ files: { ...project().files, ...run(OLD_RUN, 'complete') } })
  const clock = stand(on, world)
  const ui = await open($)
  await ui.press({ key: 'new review' })
  await choose(ui)
  await ui.press({ key: 'start' })
  await clock.advance(POLL_MS)
  expect((await labels(ui)).some(label => label.startsWith('[+]') && label.includes('src/'))).toBe(true)

  Object.assign(world.files, run(NEW_RUN, 'running'))
  await clock.advance(POLL_MS)
  expect(await shows(ui, `Run ${NEW_RUN}`)).toBe(true)
  // Another may be at work beside it.
  expect((await labels(ui)).includes('new review')).toBe(true)

  Object.assign(world.files, run(NEW_RUN, 'complete'))
  await clock.advance(POLL_MS)
  await ui.press({ key: 'new review' })
  await ui.press({ key: EXISTING })
  expect(await shows(ui, '0 picked')).toBe(true)
})

test('going back keeps the selection, and back again shows the last review', async ($, on) => {
  const world = project({ files: { ...project().files, ...run(OLD_RUN, 'complete') } })
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: 'new review' })
  await choose(ui)
  await ui.press({ key: 'back' })
  await ui.press({ key: 'back to the last review' })
  expect(await shows(ui, `Run ${OLD_RUN}`)).toBe(true)
  await ui.press({ key: 'new review' })
  await ui.press({ key: EXISTING })
  expect(await shows(ui, '1 picked')).toBe(true)
  await ui.press({ key: 'clear' })
  expect(await shows(ui, '0 picked')).toBe(true)
})

test('outside git the tree starts at the session directory', async ($, on) => {
  const world = project({ isGit: false, cwd: `${ROOT}/src` })
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: EXISTING })
  await ui.press({ key: 'mark:a.ts' })
  await ui.press({ key: 'start' })
  expect(world.ran).toEqual(['--path a.ts'])
})

test('a folder that cannot be read says so and the rest still works', async ($, on) => {
  const world = project({ locked: [`${ROOT}/src`] })
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: EXISTING })
  await ui.press({ key: 'open:src' })
  expect(await shows(ui, 'cannot be read')).toBe(true)
  await ui.press({ key: 'mark:out.log' })
  await ui.press({ key: 'start' })
  expect(world.ran).toEqual(['--path out.log'])
})

test('a review that cannot be started is reported, with the selection kept', async ($, on) => {
  const world = project({ isRefused: true })
  stand(on, world)
  const ui = await open($)
  await choose(ui)
  await ui.press({ key: 'start' })
  expect(await shows(ui, 'Could not start the review')).toBe(true)
  expect(await shows(ui, '1 picked')).toBe(true)
})

test('a file in a picked folder can be picked for itself', async ($, on) => {
  const world = project()
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: EXISTING })
  await ui.press({ key: 'mark:' })
  // Neither is reviewed on the strength of the folder's pick, so neither may
  // look as if it were.
  const row = async (name: string) => (await labels(ui)).find(label => label.includes(name))
  expect(await row('out.log')).toBe('[ ]   out.log')
  expect(await row('node_modules')).toBe('[ ]   node_modules/')
  await ui.press({ key: 'mark:out.log' })
  await ui.press({ key: 'start' })
  expect(world.ran).toEqual(['--path . --path out.log'])
})

test('another review starting shows that review and keeps the selection', async ($, on) => {
  const world = project()
  const clock = stand(on, world)
  const ui = await open($)
  await choose(ui)
  Object.assign(world.files, run(NEW_RUN, 'running', 'change'))
  await clock.advance(POLL_MS)
  Object.assign(world.files, run(NEW_RUN, 'complete', 'change'))
  await clock.advance(POLL_MS)
  // Its findings are what the person is waiting for, not the tree.
  expect(await shows(ui, `Run ${NEW_RUN}`)).toBe(true)
  await ui.press({ key: 'new review' })
  await ui.press({ key: EXISTING })
  expect(await shows(ui, '1 picked')).toBe(true)
})

test('an older run on screen does not hide the one just started', async ($, on) => {
  const older = '20251231T000000Z-000'
  const world = project({ files: { ...project().files, ...run(older, 'complete'), ...run(OLD_RUN, 'complete') } })
  const clock = stand(on, world)
  const ui = await open($)
  await ui.press({ key: 'runs' })
  const second = (await ui.findAll({ type: 'Button' })).find(found => found.key === older)
  expect(second?.key).toBe(older)
  await ui.press({ key: older })
  expect(await shows(ui, `Run ${older}`)).toBe(true)
  await ui.press({ key: 'new review' })
  await choose(ui)
  await ui.press({ key: 'edit command' })
  Object.assign(world.files, run(NEW_RUN, 'running'))
  await clock.advance(POLL_MS)
  await clock.advance(POLL_MS)
  expect(await shows(ui, `Run ${NEW_RUN}`)).toBe(true)

  // Another can be started while that one is at work.
  await ui.press({ key: 'runs' })
  await ui.press({ key: older })
  expect(await shows(ui, `Run ${older}`)).toBe(true)
  expect((await labels(ui)).includes('new review')).toBe(true)
})

// Claude desktop starts a chat in a spare folder and then moves it into the project.
test('the pane shows the reviews of the folder the session was moved to', async ($, on) => {
  const world = project({ files: { ...project().files, ...finished(ROOT, false) } })
  const clock = stand(on, world)
  const ui = await open($, '/home/pat/.claude/spares/spare-1')
  expect(await shows(ui, `Run ${ID}`)).toBe(true)
  await clock.advance(POLL_MS)
  expect(await shows(ui, `Run ${ID}`)).toBe(true)
})

test('a move leaves behind the older run that was picked, and announces no end', async ($, on) => {
  const other = '/work/other'
  const world = project({
    files: { ...project().files, ...run(OLD_RUN, 'running'), ...run(NEW_RUN, 'complete'), ...finished(other, false) },
  })
  const clock = stand(on, world)
  const ui = await open($)
  await ui.press({ key: 'runs' })
  await ui.press({ key: OLD_RUN })
  expect(await shows(ui, `Run ${OLD_RUN}`)).toBe(true)

  world.cwd = other
  world.top = `${other}\n`
  await clock.advance(POLL_MS)
  await clock.advance(POLL_MS)
  expect(await shows(ui, `Run ${ID}`)).toBe(true)
  expect(world.toasts).toEqual([])

  // Back again, the newest is on screen and not the one that was picked then.
  world.cwd = ROOT
  await clock.advance(POLL_MS)
  await clock.advance(POLL_MS)
  expect(await shows(ui, `Run ${NEW_RUN}`)).toBe(true)
})

test('a selection that was sent outlasts a move to a folder with reviews of its own', async ($, on) => {
  const there = Object.entries(run(NEW_RUN, 'complete')).map(([path, text]) => [path.replace(ROOT, '/work/other'), text])
  const world = project({ files: { ...project().files, ...Object.fromEntries(there) } })
  const clock = stand(on, world)
  const ui = await open($)
  await choose(ui)
  await ui.press({ key: 'start' })
  world.cwd = '/work/other'
  await clock.advance(POLL_MS)
  await clock.advance(POLL_MS)
  expect((await labels(ui)).some(label => label.startsWith('[+]') && label.includes('src/'))).toBe(true)
})

test('a move to a folder without a review shows none', async ($, on) => {
  const world = project({ files: { ...project().files, ...finished(ROOT, false) } })
  const clock = stand(on, world)
  const ui = await open($)
  expect(await shows(ui, `Run ${ID}`)).toBe(true)
  world.cwd = '/work/other'
  await clock.advance(POLL_MS)
  expect(await shows(ui, 'No review has been run here yet.')).toBe(true)
  expect(await shows(ui, 'adversarial-review 1.2.3')).toBe(true)
})

test('a refused review of changes is reported over an old run too', async ($, on) => {
  const world = project({ isRefused: true, files: { ...project().files, ...run(OLD_RUN, 'complete') } })
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: 'new review' })
  await ui.press({ key: CHANGES })
  expect(world.asked).toBe(1)
  expect(world.toasts.some(text => text.includes('Could not start the review'))).toBe(true)
})

test('the command is relative to where the session is, links resolved', async ($, on) => {
  // Git reports the real path; a session opened through a link would else
  // seem to be outside its own repository.
  const world = project({ cwd: '/link/repo/src' })
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: EXISTING })
  await ui.press({ key: 'mark:src' })
  await ui.press({ key: 'start' })
  expect(world.ran).toEqual(['--path .'])
})

test('a file deleted since it was marked leaves the selection', async ($, on) => {
  const world = project()
  stand(on, world)
  const ui = await open($)
  await choose(ui)
  delete world.files[`${ROOT}/src/gen/g.ts`]
  await ui.press({ key: 'back' })
  await ui.press({ key: EXISTING })
  expect(await shows(ui, '1 picked · 0 excluded')).toBe(true)
})

test('no screen gives two buttons one key', async ($, on) => {
  // The later of two would silently win.
  const world = project({ files: { ...project().files, ...run(OLD_RUN, 'complete') } })
  stand(on, world)
  const ui = await open($)
  const distinct = async () => {
    const keys = (await ui.findAll({ type: 'Button' })).map(found => found.props.hotkey).filter(key => key !== undefined)
    expect(keys.length > 0 && new Set(keys).size === keys.length).toBe(true)
  }
  await distinct()
  await ui.press({ key: 'new review' })
  await distinct()
  await ui.press({ key: EXISTING })
  await distinct()
})

test('start pressed twice asks for one review', async ($, on) => {
  const world = project()
  stand(on, world)
  const ui = await open($)
  await choose(ui)
  await Promise.all([ui.press({ key: 'start' }), ui.press({ key: 'start' })])
  expect(world.asked).toBe(1)
})

/** Moves the pane's highlight onto a row, as the arrow keys do. */
const highlight = ($: Engine, key: string) =>
  $.ui.focus({
    component: 'Pane',
    requestId: 'adversarial-review',
    plugin: 'adversarial-review',
    element: key,
    origin: { kind: 'person' },
  })

test('o opens and closes the folder whose row is highlighted', async ($, on) => {
  // The up and down keys go from name to name, so the button beside a name
  // is out of reach of someone moving by keyboard.
  const world = project()
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: EXISTING })
  await highlight($, 'mark:src')
  await ui.press({ key: 'toggle' })
  expect((await labels(ui)).some(label => label.includes('a.ts'))).toBe(true)
  // Pressing a key may move the highlight onto its own button.
  await highlight($, 'toggle')
  await ui.press({ key: 'toggle' })
  expect((await labels(ui)).some(label => label.includes('a.ts'))).toBe(false)
  await highlight($, 'mark:out.log')
  await ui.press({ key: 'toggle' })
  expect(await shows(ui, 'Move to a folder to open it.')).toBe(true)
})

test('the button beside a folder says what it does', async ($, on) => {
  const world = project()
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: EXISTING })
  const button = async () => (await ui.find({ key: 'open:src' }))?.text
  expect(await button()).toBe('▸ open')
  await ui.press({ key: 'open:src' })
  expect(await button()).toBe('▾ close')
})

test('the pane says what the reviewer concluded and what it left unchecked', async ($, on) => {
  const at = `${ROOT}/.adversarial-review/${OLD_RUN}`
  const movedOn = 'The worktree has moved on since: 1 file differs.'
  const facts = { run_id: OLD_RUN, state: 'complete', reviewer_model: 'opus', reviewer_effort: 'high', started_by: 'session', profile: 'plan', exact: { moved_on: movedOn } }
  const world = project({ files: { ...project().files, ...run(OLD_RUN, 'complete') } })
  const gaps = ['a reinstall', 'an old file'].map(what => JSON.stringify({ what, kind: 'could_not_run', why: 'no Windows' }))
  world.files[`${at}/run.json`] = JSON.stringify(facts)
  world.files[`${at}/not_checked.jsonl`] = `${gaps.join('\n')}\n`
  world.files[`${at}/conclusions.jsonl`] = `${JSON.stringify({ says: 'ready_after', after: ['F1'], why: 'It loses data.' })}\n`
  world.files[`${at}/findings.jsonl`] = `${JSON.stringify({
    id: 'F1', severity: 'high', status: 'fixed', summary: 'lost', failure_scenario: 'f', verdict: 'confirmed', dimension: 'd',
    own_severity: 'low', resolution: 'a guard', settled_command: 'npm test', settled_showed: 'all pass',
  })}\n`
  stand(on, world)
  const ui = await open($)
  const has = async (...texts: string[]) => (await Promise.all(texts.map(text => shows(ui, text)))).every(Boolean)
  const reasons = ['It loses data.', 'a reinstall', 'could not be run: no Windows']
  expect(await has(movedOn, 'Ready after F1 (fixed)', '2 not checked', 'opus at high effort · plan · started by a session')).toBe(true)
  expect(await shows(ui, reasons[0]!)).toBe(false)
  await ui.press({ key: 'why' })
  expect(await has(...reasons)).toBe(true)
  // The count stands over its own list, and not over the reason.
  const texts = (await ui.findAll({ type: 'Text' })).map(found => found.text)
  const place = (text: string) => texts.findIndex(one => one.includes(text))
  expect(place('It loses data.') < place('2 not checked') && place('2 not checked') < place('a reinstall')).toBe(true)
  await ui.press({ key: 'why' })
  expect(await shows(ui, reasons[0]!)).toBe(false)
  await ui.press({ key: 'next' })
  expect(await has('high, rated low since', 'a guard', 'npm test', 'all pass')).toBe(true)
})

const OTHER = '/work/w'
/** A project whose worktrees share one place, with what the program says of it. */
const shared = (files: Record<string, string>, worktrees = [ROOT, OTHER]): World =>
  project({
    files: { ...project().files, ...files },
    answer: job =>
      job === 'plugin where' ? { folders: [`${ROOT}/.adversarial-review`, `${OTHER}/.adversarial-review`], worktrees } : {},
  })
/** A run of a worktree, kept in the main checkout, or in `at`. */
const kept = (id: string, state: string, part: Record<string, unknown> = {}, at = ROOT): Record<string, string> => {
  const [folder, finding] = [`${at}/.adversarial-review/${id}`, { ...FINDING, file: 'src/a.ts' }]
  return {
    [`${folder}/run.json`]: JSON.stringify({ run_id: id, state, target: 'change', review: 'blind', scope: 'it', ...part }),
    [`${folder}/findings.jsonl`]: `${JSON.stringify(finding)}\n`,
    [`${folder}/checks.jsonl`]: '',
  }
}
const IN_W = { worktree: OTHER, branch: 'feature' }

test('the reviews of all worktrees are listed, those at work first, each with its worktree', async ($, on) => {
  const newest = '20260104T000000Z-ddd'
  const world = shared({
    ...kept(OLD_RUN, 'running', IN_W),
    ...kept(newest, 'complete', { branch: 'main' }),
    ...kept(NEW_RUN, 'complete', {}, OTHER),
    ...kept('20251231T000000Z-000', 'complete', { worktree: '/work/gone' }),
  })
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: 'runs' })
  const rows = (await ui.findAll({ type: 'Button' })).filter(found => /^\d{8}T/.test(found.key ?? '')).map(found => found.text)
  expect(rows.map(row => ['feature', 'main', ' w ', 'gone (removed)'].find(name => row.includes(name)))).toEqual(['feature', 'main', ' w ', 'gone (removed)'])
  expect(rows[0]).toContain('running')
})

test('a finding’s file is that of the worktree reviewed, or of the main checkout once that is gone', async ($, on) => {
  const lines = (word: string) => Array.from({ length: 5 }, () => `${word}\n`).join('')
  const files = { ...kept(OLD_RUN, 'complete', IN_W), [`${ROOT}/src/a.ts`]: lines('main'), [`${OTHER}/src/a.ts`]: lines('other') }
  const world = shared(files)
  const clock = stand(on, world)
  const ui = await open($)
  await ui.press({ key: 'F1' })
  await ui.press({ key: 'open' })
  expect(jobs(world).find(({ job }) => job === 'plugin open')?.given).toMatchObject({ root: OTHER })
  const code = async () => (await ui.findAll({ type: 'Code' })).map(found => found.text).join('')
  expect(await code()).toContain('other')
  expect(await shows(ui, 'feature')).toBe(true)

  world.answer = job => (job === 'plugin where' ? { folders: [`${ROOT}/.adversarial-review`], worktrees: [ROOT] } : {})
  await clock.advance(20 * POLL_MS)
  await ui.press({ key: 'F1' })
  expect(await code()).toContain('main')
  expect(await shows(ui, 'Its worktree is gone')).toBe(true)
})

test('several reviews at once are added up, and the end of each is told', async ($, on) => {
  const [first, second] = [OLD_RUN, NEW_RUN]
  const world = shared({ ...kept(first, 'running', IN_W), ...kept(second, 'running', { branch: 'main' }) })
  const clock = stand(on, world)
  const ui = await open($)
  expect(world.status).toBe('2 reviews: 2H 0M 0L · running')
  expect(await shows(ui, `Run ${second}`)).toBe(true)
  expect(await shows(ui, '1 more running')).toBe(true)

  // The one that is not shown ends.
  Object.assign(world.files, kept(first, 'complete', IN_W))
  await clock.advance(POLL_MS)
  expect(world.status).toBe('review: 1H 0M 0L · running')
  expect(world.toasts).toEqual(['Adversarial review complete: review: 1H 0M 0L · complete (feature)'])
  expect(await shows(ui, `Run ${second}`)).toBe(true)
  await clock.advance(POLL_MS)
  Object.assign(world.files, kept(second, 'complete', { branch: 'main' }))
  await clock.advance(POLL_MS)
  expect([world.status, world.toasts.length]).toEqual([undefined, 2])
})

test('a review that starts takes the pane only from one that is over', async ($, on) => {
  const third = '20260104T000000Z-ddd'
  const world = shared(kept(OLD_RUN, 'running', IN_W))
  const clock = stand(on, world)
  const ui = await open($)
  Object.assign(world.files, kept(NEW_RUN, 'running', { branch: 'main' }))
  await clock.advance(POLL_MS)
  expect(await shows(ui, `Run ${OLD_RUN}`)).toBe(true)
  // Its end is still there to be read, though another is at work.
  Object.assign(world.files, kept(OLD_RUN, 'complete', IN_W))
  await clock.advance(2 * POLL_MS)
  expect(await shows(ui, `Run ${OLD_RUN}`)).toBe(true)
  Object.assign(world.files, kept(third, 'running', { branch: 'main' }))
  await clock.advance(POLL_MS)
  expect(await shows(ui, `Run ${third}`)).toBe(true)

  // One that the person picked stays, whatever starts.
  await ui.press({ key: 'runs' })
  await ui.press({ key: OLD_RUN })
  Object.assign(world.files, kept('20260105T000000Z-eee', 'running', { branch: 'main' }))
  await clock.advance(2 * POLL_MS)
  expect(await shows(ui, `Run ${OLD_RUN}`)).toBe(true)
})

test('a review of another worktree leaves what the person is choosing', async ($, on) => {
  const world = shared(kept(OLD_RUN, 'complete', { branch: 'main' }))
  const clock = stand(on, world)
  const ui = await open($)
  await ui.press({ key: 'new review' })
  await choose(ui)
  await ui.press({ key: 'edit command' })
  Object.assign(world.files, kept(NEW_RUN, 'running', { ...IN_W, target: 'path' }))
  await clock.advance(2 * POLL_MS)
  expect((await labels(ui)).some(label => label.startsWith('[+]') && label.includes('src/'))).toBe(true)
  Object.assign(world.files, kept('20260104T000000Z-ddd', 'running', { branch: 'main', target: 'path' }))
  await clock.advance(2 * POLL_MS)
  expect(await shows(ui, 'Run 20260104T000000Z-ddd')).toBe(true)
})

test('a worktree within the main checkout is another one still', async ($, on) => {
  const inner = `${ROOT}/.claude/worktrees/x`
  const world = { ...shared(kept(OLD_RUN, 'complete', { worktree: inner, branch: 'x' }), [ROOT, inner]), cwd: inner, top: `${inner}\n` }
  world.files[`${inner}/src/a.ts`] = ''
  const clock = stand(on, world)
  const ui = await open($, inner)
  await ui.press({ key: 'new review' })
  await ui.press({ key: EXISTING })
  Object.assign(world.files, kept(NEW_RUN, 'running', { branch: 'main' }))
  await clock.advance(2 * POLL_MS)
  expect(await shows(ui, '0 picked')).toBe(true)
})

test('a review whose chat was closed is not at work for ever', async ($, on) => {
  // Nothing in it has changed for longer than any reviewer is silent.
  const world = project({ files: { ...project().files, ...run(OLD_RUN, 'running'), ...run(NEW_RUN, 'complete') } })
  const clock = stand(on, world)
  await clock.advance(20 * 60_000)
  const now = clock.now()
  world.changed = path => (path.includes(OLD_RUN) ? now - 11 * 60_000 : now)
  const ui = await open($)
  expect(world.status).toBe(undefined)
  expect(await shows(ui, 'more running')).toBe(false)
  for (const path of Object.keys(world.files)) if (path.includes(`/${NEW_RUN}/`)) delete world.files[path]
  await clock.advance(POLL_MS)
  expect(await shows(ui, `Run ${OLD_RUN}`)).toBe(true)
  // One that starts is shown, though that one says that it is running.
  Object.assign(world.files, run('20260104T000000Z-ddd', 'running'))
  await clock.advance(POLL_MS)
  expect(await shows(ui, 'Run 20260104T000000Z-ddd')).toBe(true)
  expect(world.toasts).toEqual([])
})

test('no end is told of a review that goes on out of sight', async ($, on) => {
  const world = project({ files: { ...project().files, ...run(OLD_RUN, 'running') } })
  const clock = stand(on, world)
  await open($)
  const later = Array.from({ length: 24 }, (_, at) => `202602${String(at + 1).padStart(2, '0')}T000000Z-aaa`)
  for (const id of later) Object.assign(world.files, run(id, 'complete'))
  await clock.advance(2 * POLL_MS)
  expect(world.toasts).toEqual([])
  Object.assign(world.files, run(OLD_RUN, 'complete'))
  await clock.advance(POLL_MS)
  expect(world.toasts.length).toBe(1)
})

test('a run names its worktree also where each keeps its own now', async ($, on) => {
  const world = shared({ ...kept(OLD_RUN, 'complete', IN_W), [`${OTHER}/src/a.ts`]: 'other\n' })
  world.answer = job => (job === 'plugin where' ? { folders: [], worktrees: [ROOT, OTHER], copies: {} } : {})
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: 'F1' })
  await ui.press({ key: 'open' })
  expect(jobs(world).find(({ job }) => job === 'plugin open')?.given).toMatchObject({ root: OTHER })
  expect(await shows(ui, 'feature')).toBe(true)
})

test('a session reached through a link knows its own review', async ($, on) => {
  const world = { ...shared(kept(OLD_RUN, 'complete', { branch: 'main' })), cwd: '/link/repo' }
  const clock = stand(on, world)
  const ui = await open($, '/link/repo')
  await ui.press({ key: 'new review' })
  await choose(ui)
  await ui.press({ key: 'start' })
  Object.assign(world.files, kept(NEW_RUN, 'running', { branch: 'main', target: 'path' }))
  await clock.advance(2 * POLL_MS)
  expect(await shows(ui, `Run ${NEW_RUN}`)).toBe(true)
})

test('once a worktree is gone its code is that of the copy, while there is one', async ($, on) => {
  const copy = '/home/pat/.cache/adversarial-review/1/w'
  const world = shared({ ...kept(OLD_RUN, 'complete', IN_W), [`${copy}/src/a.ts`]: 'reviewed\n', [`${ROOT}/src/a.ts`]: 'main\n' })
  world.answer = job =>
    job === 'plugin where'
      ? { folders: [`${ROOT}/.adversarial-review`], worktrees: [ROOT], copies: { [`${ROOT}/.adversarial-review/${OLD_RUN}`]: copy } }
      : {}
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: 'F1' })
  expect((await ui.findAll({ type: 'Code' })).map(found => found.text).join('')).toContain('reviewed')
  expect(await shows(ui, 'as it was reviewed')).toBe(true)
  await ui.press({ key: 'open' })
  expect(jobs(world).find(({ job }) => job === 'plugin open')?.given).toMatchObject({ root: ROOT })
})

test('a closed run is deleted from the folder it lies in', async ($, on) => {
  const world = shared(kept(OLD_RUN, 'complete', { closed: { by: 'agent' } }, OTHER))
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: 'delete run' })
  await ui.press({ key: 'delete' })
  expect(jobs(world).find(({ job }) => job === 'tool delete')?.given).toEqual({ cwd: OTHER, run: `${OTHER}/.adversarial-review/${OLD_RUN}` })
})

test('where the reviews are is asked seldom, and at once after a tool was used', async ($, on) => {
  const world = project()
  const clock = stand(on, world)
  await open($)
  const count = () => world.located
  const before = count()
  await clock.advance(30 * POLL_MS)
  expect(count()).toBe(before)
  await clock.advance(150 * POLL_MS)
  expect(count()).toBe(before + 1)
  await call($, 'review_run', { action: 'list' })
  await clock.advance(POLL_MS)
  expect(count()).toBe(before + 2)
})

test('a finding that cannot be read is announced', async ($, on) => {
  const files = { ...project().files, ...run(OLD_RUN, 'complete') }
  files[`${ROOT}/.adversarial-review/${OLD_RUN}/findings.jsonl`] = '{"id": "\\d"}\n'
  stand(on, project({ files }))
  const ui = await open($)
  expect(await shows(ui, '1 finding could not be read')).toBe(true)
})

const ID = '20260103T000000Z-ccc'
const FINDING = { id: 'F1', severity: 'high', status: 'open', summary: 'Bad', failure_scenario: 'f', verdict: 'confirmed', file: 'src/a.ts', line: 1 }

/** A finished run under `root`, closed or not, with one finding. */
const finished = (root: string, isClosed: boolean): Record<string, string> => ({
  [`${root}/.adversarial-review/${ID}/run.json`]: JSON.stringify({
    run_id: ID,
    state: 'complete',
    review: 'blind',
    ...(isClosed ? { closed: { by: 'agent' } } : {}),
  }),
  [`${root}/.adversarial-review/${ID}/findings.jsonl`]: `${JSON.stringify(isClosed ? { ...FINDING, status: 'fixed' } : FINDING)}\n`,
  [`${root}/.adversarial-review/${ID}/checks.jsonl`]: '',
})

const call = ($: Engine, tool: string, input: Record<string, unknown>) =>
  $.tool.call({ tool: `mcp__adversarial-review__${tool}`, ...input } as unknown as Parameters<Engine['tool']['call']>[0])

test('Claude’s tools reach the program, and what it refuses comes back in its words', async ($, on) => {
  const world = project({ cwd: `${ROOT}/src`, answer: job => (job === 'tool note' ? { recorded: true } : { runs: [] }) })
  stand(on, world)
  await open($)
  expect(world.tools).toEqual(['review_start', 'review_target', 'review_run', 'review_note', 'review_delete'].map(name => `${name}, when needed`))
  const finding = { id: 'F1', summary: "it's \"so\" $(x)" }
  expect((await call($, 'review_note', { run: '/r', finding })).result).toBe('{"recorded":true}')
  await call($, 'review_target', { action: 'measure', code: { paths: ['.'] } })
  await call($, 'review_run', { action: 'list', cwd: '/other' })
  await call($, 'review_delete', { run: ID })
  const path = 'programs/macos-arm64/adversarial-review'
  const cwd = `${ROOT}/src`
  expect(world.asks).toEqual([
    { path, job: 'tool note', given: { cwd, run: '/r', finding } },
    { path, job: 'tool target', given: { cwd, action: 'measure', code: { paths: ['.'] } } },
    { path, job: 'tool run', given: { cwd: '/other', action: 'list' } },
    { path, job: 'tool delete', given: { cwd, run: ID } },
  ])
  world.answer = () => {
    throw new Error("field 'line' must be an integer")
  }
  // Measuring a large project takes longer than the host allows by itself.
  expect(world.limits).toEqual([60_000, 60_000, 60_000, 60_000])
  expect((await call($, 'review_note', { run: '/r', finding })).deny).toBe("field 'line' must be an integer")
})

// A reviewer that could start one would have reviews start reviews.
test('only the session itself starts a review, and no agent of it', async ($, on) => {
  const world = project({ answer: () => ({ run: '/r' }) })
  stand(on, world)
  await open($)
  const asked = { change: { scope: 'uncommitted' }, described: 'it', effort: 'high' }
  expect((await call($, 'review_start', { ...asked, agentId: 'a1' })).deny).toMatch(/only the session itself/)
  expect(world.asks).toEqual([])
  expect((await call($, 'review_start', asked)).result).toBe('{"run":"/r"}')
  expect(world.asks).toEqual([{ path: 'programs/macos-arm64/adversarial-review', job: 'tool start', given: { cwd: ROOT, ...asked } }])
  // Its reviewers record what they find all the same.
  expect((await call($, 'review_note', { run: '/r', agentId: 'a1' })).result).toBe('{"run":"/r"}')
})

// The shell may be in a worktree that a command just removed.
test('the tools and the tree work when the folder the shell is in was deleted', async ($, on) => {
  const world = project({ isFolderGone: true, answer: () => ({ runs: [] }) })
  stand(on, world)
  const ui = await open($)
  expect((await call($, 'review_run', { action: 'list' })).result).toBe('{"runs":[]}')
  await choose(ui)
  // Only git says so.
  expect(await shows(ui, '(git-ignored)')).toBe(true)
})

test('on a computer without a build the tools say so', async ($, on) => {
  const world = project({ machine: { sysname: 'FreeBSD', machine: 'x86_64' } })
  stand(on, world)
  await open($)
  expect((await call($, 'review_run', { action: 'list' })).deny).toMatch(/no build of .* for FreeBSD x86_64/)
  expect(world.asks).toEqual([])
})

test('a finding’s file is opened by the program, whose reason is shown when it is not', async ($, on) => {
  const world = project({ files: { ...project().files, ...finished(ROOT, false) } })
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: 'next' })
  await ui.press({ key: 'open' })
  expect(world.asks).toEqual([
    { path: 'programs/macos-arm64/adversarial-review', job: 'plugin open', given: { root: ROOT, file: 'src/a.ts', line: 1 } },
  ])
  expect(world.toasts).toEqual([])
  world.answer = () => {
    throw new Error('no editor was found')
  }
  await ui.press({ key: 'open' })
  expect(world.toasts).toEqual(['Not opened: no editor was found.'])
})

test('a closed run is deleted by the program, once the person said yes', async ($, on) => {
  const world = project({ files: { ...project().files, ...finished(ROOT, true) } })
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: 'delete run' })
  expect(world.asks).toEqual([])
  world.answer = () => {
    throw new Error('only a closed run can be deleted')
  }
  await ui.press({ key: 'delete' })
  expect(world.asks.map(({ job, given }) => [job, given])).toEqual([['tool delete', { cwd: ROOT, run: `${ROOT}/.adversarial-review/${ID}` }]])
  expect(world.toasts).toEqual(['Could not delete the run: only a closed run can be deleted.'])
  world.answer = () => ({})
  await ui.press({ key: 'delete run' })
  await ui.press({ key: 'delete' })
  expect(world.toasts.at(-1)).toBe(`Deleted run ${ID}.`)
})

test('the pane shows no review once the only one is deleted', async ($, on) => {
  const world = project({ files: { ...project().files, ...finished(ROOT, true) } })
  stand(on, world)
  const ui = await open($)
  world.answer = () => {
    world.files = project().files
    return {}
  }
  await ui.press({ key: 'delete run' })
  await ui.press({ key: 'delete' })
  expect(await shows(ui, 'No review has been run here yet.')).toBe(true)
})

// The ID is read from a file that agents write.
test('a run whose ID is no ID is not deleted', async ($, on) => {
  const files = finished(ROOT, true)
  const path = `${ROOT}/.adversarial-review/${ID}/run.json`
  const world = project({ files: { ...files, [path]: (files[path] ?? '').replace(ID, '../../src') } })
  stand(on, world)
  const ui = await open($)
  await ui.press({ key: 'delete run' })
  await ui.press({ key: 'delete' })
  expect(world.asks).toEqual([])
  expect(world.toasts).toEqual(['Refused: that is not a run of this project.'])
})

test('a finding with an odd line is still opened', async ($, on) => {
  const files = finished(ROOT, false)
  const path = `${ROOT}/.adversarial-review/${ID}/findings.jsonl`
  const lines = [1.5, -1].map((line, n) => JSON.stringify({ ...FINDING, id: `F${n + 1}`, line }))
  const world = project({ files: { ...files, [path]: `${lines.join('\n')}\n` } })
  stand(on, world)
  const ui = await open($)
  for (const _ of lines) {
    await ui.press({ key: 'next' })
    await ui.press({ key: 'open' })
  }
  expect(world.asks.map(({ given }) => (given as { line: number }).line)).toEqual([1, 0])
})

const WIN = 'C:/Work/repo'
const windows = (part: Partial<World> = {}): World =>
  project({
    machine: { sysname: 'Windows_NT', machine: 'x86_64' },
    env: { USERPROFILE: 'C:\\Users\\pat', HOME: '/c/Users/pat' },
    cwd: 'c:\\Work\\repo\\src',
    top: `${WIN}\n`,
    files: { [`${WIN}/src/a.ts`]: 'one\ntwo\n', [`${WIN}/src/gen/g.ts`]: '', [`${WIN}/lib/b.ts`]: '' },
    ...part,
  })

test('on Windows the last review is found from a folder below, and its code shown', async ($, on) => {
  const world = windows()
  Object.assign(world.files, finished(WIN, false))
  stand(on, world)
  const ui = await open($, world.cwd)
  expect((await labels(ui)).some(label => label.includes('Bad'))).toBe(true)
  await ui.press({ key: 'next' })
  expect((await ui.findAll({ type: 'Code' })).some(found => found.text.includes('one'))).toBe(true)
  await ui.press({ key: 'open' })
  expect(world.asks).toEqual([
    { path: 'programs/windows-x86_64/adversarial-review.exe', job: 'plugin open', given: { root: WIN, file: 'src/a.ts', line: 1 } },
  ])
})

test('on Windows files are picked and sent from where the session is', async ($, on) => {
  const world = windows({
    files: {
      [`${WIN}/src/a.ts`]: '',
      [`${WIN}/lib/b.ts`]: '',
      [`${WIN}/made/c.ts`]: '',
      'C:/Users/pat/.claude/adversarial-review.toml': '[path]\nbuild_folders = ["made"]\n',
    },
  })
  stand(on, world)
  const ui = await open($, world.cwd)
  await ui.press({ key: EXISTING })
  expect((await labels(ui)).some(label => label.includes('made/'))).toBe(true)
  expect(await shows(ui, 'build output or dependencies?')).toBe(true)
  await ui.press({ key: 'mark:src' })
  await ui.press({ key: 'mark:lib' })
  await ui.press({ key: 'start' })
  expect(world.ran).toEqual(['--path ../lib --path .'])
})

for (const isBare of [false, true]) {
  test(`in a linked worktree the picker goes by the ${isBare ? 'shipped settings, with a bare repository' : 'main checkout’s personal file'}`, async ($, on) => {
    const world = project({})
    world.main = '/main'
    world.isBare = isBare
    world.files = {
      [`${ROOT}/made/c.ts`]: '',
      '/main/.claude/adversarial-review.local.toml': '[path]\nbuild_folders = ["made"]\n',
    }
    stand(on, world)
    const ui = await open($, world.cwd)
    await ui.press({ key: EXISTING })
    expect((await labels(ui)).some(label => label.includes('made/'))).toBe(true)
    expect(await shows(ui, 'build output or dependencies?')).toBe(!isBare)
  })
}

for (const [system, made] of [['a Mac', project], ['Windows', windows]] as const) {
  test(`on ${system} a link is labeled by where it leads`, async ($, on) => {
    const world = made({})
    const root = world.top.trim()
    world.cwd = root === ROOT ? ROOT : 'C:\\Work\\repo'
    world.files = { [`${root}/src/a.ts`]: '', [`${root}/in/x`]: '', [`${root}/out/x`]: '' }
    world.links = { [`${root}/in`]: `${root}/src`, [`${root}/out`]: `${root}-other/src` }
    stand(on, world)
    const ui = await open($, world.cwd)
    await ui.press({ key: EXISTING })
    expect(await shows(ui, 'link to a folder')).toBe(true)
    expect(await shows(ui, 'link outside the project')).toBe(true)
  })
}

test('a project on a shared folder is said to be out of reach', async ($, on) => {
  const world = windows({ cwd: '\\\\server\\share\\app', files: {} })
  stand(on, world)
  const ui = await open($, world.cwd)
  expect(await shows(ui, 'shared folder')).toBe(true)
})

const HANDOFF = '/home/pat/.claude/adversarial-review/handoff'
const PICKED = { root: ROOT, what: { scope: 'code', marks: { src: 'picked', 'src/gen': 'excluded' } }, deep: true }
const starting = (isInteractive: boolean) => ({ cwd: ROOT, surface: 'terminal' as const, isInteractive })
const jobs = (world: World) => world.asks

test('with no terminal view open a chat runs nothing', async ($, on) => {
  const world = project()
  const clock = stand(on, world)
  await $.session.start(starting(true))
  await clock.advance(5 * POLL_MS)
  world.files[`${HANDOFF}/chat-another.json`] = ''
  world.files[`${HANDOFF}/give-another-1.json`] = ''
  await clock.advance(5 * POLL_MS)
  expect(jobs(world)).toEqual([])
})

test('a chat answers a terminal view, and starts what it is handed once', async ($, on) => {
  let review: unknown = null
  const world = project({
    said: ['Fix the rounding'],
    env: { HOME: '/home/pat', CLAUDE_CODE_ENTRYPOINT: 'cli' },
    answer: () => {
      const given = review
      review = null
      return { review: given }
    },
  })
  const clock = stand(on, world)
  world.files[`${HANDOFF}/call-1.json`] = ''
  await $.session.start(starting(true))
  await clock.advance(POLL_MS)
  const chat = { id: 'chat-1', app: 'Claude Code', name: 'Fix the rounding', is_busy: false }
  expect(jobs(world)[0]).toEqual({ path: 'programs/macos-arm64/adversarial-review', job: 'plugin meet', given: { cwd: ROOT, chat } })
  expect(world.ran).toEqual([])
  review = PICKED
  await clock.advance(3 * POLL_MS)
  expect(world.ran).toEqual(['--path src --exclude src/gen deep'])
})

// The chat is at work, and the command waits for it: a second review was once
// dropped here, while the view said that the chat had it.
test('a second review is started too, while the first still waits', async ($, on) => {
  const waiting = [PICKED, { ...PICKED, what: { scope: 'uncommitted' }, deep: false }]
  const world = project({ isAtWork: true, answer: job => (job === 'plugin meet' ? { review: waiting.shift() ?? null } : {}) })
  const clock = stand(on, world)
  world.files[`${HANDOFF}/call-1.json`] = ''
  await $.session.start(starting(true))
  await clock.advance(3 * POLL_MS)
  expect(world.ran).toEqual(['--path src --exclude src/gen deep', '--uncommitted'])
})

// It would start in the middle of a script, with nobody to answer its questions.
test('a script’s session answers no view', async ($, on) => {
  const world = project()
  const clock = stand(on, world)
  world.files[`${HANDOFF}/call-1.json`] = ''
  await $.session.start(starting(false))
  await clock.advance(2 * POLL_MS)
  expect(jobs(world)).toEqual([])
})

test('a chat in an editor answers, though it starts as a script does', async ($, on) => {
  const env = {
    HOME: '/home/pat',
    CLAUDE_CODE_ENTRYPOINT: 'sdk-ts',
    CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS: '1',
    ZED_ENVIRONMENT: 'worktree-shell',
  }
  const world = project({ env, answer: () => ({ review: null }) })
  const clock = stand(on, world)
  world.files[`${HANDOFF}/call-1.json`] = ''
  await $.session.start(starting(false))
  await clock.advance(POLL_MS)
  expect(jobs(world)[0]?.given).toMatchObject({ chat: { app: 'Zed', name: '' } })
})

test('a chat at work says so, until its own turn ends', async ($, on) => {
  const world = project({ answer: () => ({ review: null }) })
  const clock = stand(on, world)
  on('turn.complete', () => ({ text: '' }) as never)
  world.files[`${HANDOFF}/call-1.json`] = ''
  await $.session.start(starting(true))
  const isBusy = async () => {
    await clock.advance(POLL_MS)
    return (jobs(world).at(-1)?.given as { chat: { is_busy: boolean } }).chat.is_busy
  }
  await $.turn.start({ text: 'go', turnId: 't1' })
  expect(await isBusy()).toBe(true)
  const end = { turnId: 't1', stopReason: 'end_turn', answer: '' } as unknown as Parameters<typeof $.turn.complete>[0]
  await $.turn.complete({ ...end, agentId: 'a1' })
  expect(await isBusy()).toBe(true)
  await $.turn.complete(end)
  expect(await isBusy()).toBe(false)
  // An agent in the background wakes while nobody asked the chat for anything.
  await $.turn.start({ text: '', turnId: 't2', agentId: 'a1' })
  expect(await isBusy()).toBe(false)
  await $.turn.start({ text: 'go', turnId: 't3' })
  await $.turn.start({ text: '', turnId: 't4', agentId: 'a1' })
  expect(await isBusy()).toBe(true)
})

const USAGE = { input_tokens: 38, cache_creation_input_tokens: 207051, cache_read_input_tokens: 2465439, output_tokens: 30883, model: 'claude-opus-5-6' }
/** Ends a turn of an agent, or of the chat itself. */
const endTurn = ($: Engine, agentId: string | undefined, usage: unknown = USAGE) =>
  $.turn.complete({ turnId: 't', stopReason: 'end_turn', answer: '', durationMs: 359000, isAborted: false, agentId, usage } as unknown as Parameters<typeof $.turn.complete>[0])
/** Has the session start an agent, which gets this ID. */
const spawn = async ($: Engine, world: World, agentId: string, prompt: string, parentAgentId?: string) => {
  world.nextAgent = agentId
  await $.agent.spawn({ prompt, description: 'd', parentAgentId } as Parameters<Engine['agent']['spawn']>[0])
}
const costs = (world: World) => jobs(world).filter(({ job }) => job === 'plugin used').map(({ given }) => given)

test('what a reviewer used is passed on when its turn ends', async ($, on) => {
  const world = project({ answer: () => ({ recorded: true }) })
  stand(on, world)
  on('turn.complete', () => ({ text: '' }) as never)
  await $.session.start(starting(true))
  const folder = `${ROOT}/.adversarial-review/${OLD_RUN}`
  await spawn($, world, 'a1', `Read \`${folder}/brief.md\` and follow it.`)
  await endTurn($, 'a1')
  const used = { run: folder, agent: 'a1', role: 'reviewer', model: 'claude-opus-5-6', input: 38, cache_write: 207051, cache_read: 2465439, output: 30883, ms: 359000 }
  expect(costs(world)).toEqual([{ run: folder, agent: 'a1', role: 'reviewer', what: 'began' }, used])
  // One that waited for something goes on in another turn.
  await endTurn($, 'a1')
  // Neither the chat, nor an agent of something else, nor a turn that used nothing.
  await endTurn($, undefined)
  await endTurn($, 'a2')
  await endTurn($, 'a1', null)
  expect(costs(world).slice(2)).toEqual([used, { run: folder, agent: 'a1', role: 'reviewer', what: 'cut_off' }])
})

test('what an agent of a review starts itself is the review’s too', async ($, on) => {
  const world = project({ answer: () => ({ recorded: true }) })
  stand(on, world)
  on('turn.complete', () => ({ text: '' }) as never)
  await $.session.start(starting(true))
  const folder = `${ROOT}/.adversarial-review/${OLD_RUN}`
  await spawn($, world, 'a1', `Read \`${folder}/brief.md\` and follow it.`)
  await spawn($, world, 'a2', 'Find the callers.', 'a1')
  await spawn($, world, 'a3', 'Find theirs.', 'a2')
  await spawn($, world, 'b1', 'Find the callers.', 'b0')
  for (const agent of ['a3', 'a2', 'b1']) await endTurn($, agent)
  const ended = costs(world).filter(one => 'model' in (one as object))
  expect(ended).toMatchObject([{ run: folder, agent: 'a3', role: 'helper' }, { run: folder, agent: 'a2', role: 'helper' }])
})

test('an agent that was started before the plugin was loaded again is known by its note', async ($, on) => {
  const world = project({ answer: () => ({ recorded: true }) })
  stand(on, world)
  on('turn.complete', () => ({ text: '' }) as never)
  await $.session.start(starting(true))
  const folder = `${ROOT}/.adversarial-review/${OLD_RUN}`
  const note = { run: folder, check: { name: 'x', covered: 'y' } }
  await call($, 'review_note', { ...note, agentId: 'a7' })
  await call($, 'review_note', note)
  await endTurn($, 'a7')
  await endTurn($, undefined)
  expect(costs(world)).toMatchObject([{ run: folder, agent: 'a7', role: 'reviewer' }])
})

test('a reviewer’s transcript is looked at when it stops, and no other agent’s', async ($, on) => {
  const world = project({ answer: () => ({ looked: true }) })
  stand(on, world)
  on('classic.SubagentStop', () => ({}) as never)
  await $.session.start(starting(true))
  const folder = `${ROOT}/.adversarial-review/${OLD_RUN}`
  await spawn($, world, 'a1', `Read \`${folder}/brief.md\` and follow it.`)
  const stop = (agent: string) =>
    $.classic.SubagentStop({ agent_id: agent, agent_transcript_path: `/home/t/${agent}.jsonl`, agent_type: 'general-purpose' } as unknown as Parameters<typeof $.classic.SubagentStop>[0])
  await stop('a1')
  await stop('a2')
  expect(jobs(world).filter(({ job }) => job === 'plugin saw')).toMatchObject([{ given: { run: folder, transcript: '/home/t/a1.jsonl' } }])
})

test('a cost that cannot be kept stops no turn', async ($, on) => {
  const world = project({
    answer: () => {
      throw new Error('the run is gone')
    },
  })
  stand(on, world)
  let ended = 0
  on('turn.complete', () => {
    ended += 1
    return { text: '' } as never
  })
  await $.session.start(starting(true))
  await spawn($, world, 'a1', `Read \`${ROOT}/.adversarial-review/${OLD_RUN}/brief.md\` and follow it.`)
  await endTurn($, 'a1')
  expect([ended, world.toasts]).toEqual([1, []])
})

test('the pane says what a review cost, in the program’s words', async ($, on) => {
  const folder = `${ROOT}/.adversarial-review/${OLD_RUN}`
  const world = project({
    files: { ...project().files, ...run(OLD_RUN, 'complete') },
    answer: () => ({ folders: [], worktrees: [], copies: {}, costs: { [folder]: '$2.15 at list prices · 6 min' } }),
  })
  stand(on, world)
  expect(await shows(await open($), '$2.15 at list prices · 6 min')).toBe(true)
})

test('a reviewer with a copy to build in may be silent for longer', async ($, on) => {
  const files = run(OLD_RUN, 'running')
  const file = Object.keys(files).find(name => name.endsWith('/run.json')) ?? ''
  files[file] = JSON.stringify({ ...JSON.parse(files[file] ?? '{}'), exact: { kind: 'staged', base: 'a', tree: 'b' } })
  const world = project({ files: { ...project().files, ...files, ...run(NEW_RUN, 'complete') } })
  const clock = stand(on, world)
  await clock.advance(60 * 60_000)
  let silentFor = 44
  world.changed = path => clock.now() - (path.includes(OLD_RUN) ? silentFor * 60_000 : 0)
  await open($)
  expect(world.status).not.toBe(undefined)
  silentFor = 46
  await clock.advance(POLL_MS)
  await clock.advance(POLL_MS)
  expect(world.status).toBe(undefined)
})

test('a cost is found where the session came by a link', async ($, on) => {
  const world = project({
    files: { ...project().files, ...run(OLD_RUN, 'complete') },
    answer: () => ({ costs: { [`/real/place/.adversarial-review/${OLD_RUN}`]: '$1.00 at list prices' } }),
  })
  stand(on, world)
  expect(await shows(await open($), '$1.00 at list prices')).toBe(true)
})

test('a name that could run something is not started, and the person is told', async ($, on) => {
  const world = project({ answer: () => ({ review: { ...PICKED, what: { scope: 'branch', base: 'a`id`' } } }) })
  const clock = stand(on, world)
  world.files[`${HANDOFF}/give-chat-1-x.json`] = ''
  await $.session.start(starting(true))
  await clock.advance(POLL_MS)
  expect(world.ran).toEqual([])
  expect(world.toasts[0]).toContain('backtick')
})

test('a copy that is there is kept up to date, and nothing is run without one', async ($, on) => {
  const world = project()
  stand(on, world)
  await $.session.start(starting(true))
  expect(world.asks).toEqual([])
  world.files['/home/pat/.claude/adversarial-review/bin/adversarial-review'] = ''
  await $.session.start(starting(true))
  expect(world.asks.map(({ job, given }) => [job, given])).toEqual([
    ['plugin install', { folder: '/home/pat/.claude/adversarial-review/bin', is_update: true }],
  ])
})

test('/review-terminal has the program copy itself and says how to start it', async ($, on) => {
  const world = project({ answer: job => (job === 'plugin install' ? { path: 'x', version: '0.9.1' } : {}) })
  stand(on, world)
  await $.session.start(starting(true))
  const type = () =>
    $.command.run({ command: 'review-terminal', args: '', origin: { kind: 'composer' }, presentation: { isFullscreen: false, columns: 80 } })
  expect((await type()).text).toBe(terminalWords(false, '0.9.1'))
  const folder = '/home/pat/.claude/adversarial-review/bin'
  expect(world.asks.map(({ given }) => given)).toEqual([{ folder, is_update: false }])
  world.answer = () => {
    throw new Error('the program could not be copied: no room')
  }
  expect((await type()).text).toBe('The terminal view could not be put in place: the program could not be copied: no room')
})

/** What `/review-pane` says to these words. */
const typed = async ($: Engine, args: string): Promise<string> => {
  const said = await $.command.run({ command: 'review-pane', args, origin: { kind: 'composer' }, presentation: { isFullscreen: false, columns: 80 } })

  return (said as { text: string }).text
}

test('turned off, the reviews give nothing and follow nobody, and say how they come on again', async ($, on) => {
  const file = '/home/pat/.claude/adversarial-review/off'
  const world = project({ files: { ...project().files, ...run(OLD_RUN, 'running'), [file]: '' } })
  const clock = stand(on, world)
  const closed: string[] = []
  on('ui.panes', () => ({ value: [{ id: 'adversarial-review', title: 'Adversarial review', isShown: true, isFocused: false, isPlaced: true }] }))
  on('ui.close', (_$, e) => {
    closed.push(e.id)
    return { value: undefined }
  })
  on('fs.remove', (_$, e) => {
    delete world.files[asGiven(e.path, world)]
    return { value: undefined }
  })
  on('fs.write', (_$, e) => {
    world.files[asGiven(e.path, world)] = String(e.text)
    return { value: undefined }
  })
  const start = () => $.session.start({ cwd: ROOT, surface: 'terminal', isInteractive: true })
  await start()
  expect(world.tools).toEqual([])
  expect(closed).toEqual(['adversarial-review'])
  await $.agent.spawn({ prompt: `Run folder: ${ROOT}/.adversarial-review/${OLD_RUN}`, description: 'review', subagentType: 'general-purpose' } as Parameters<Engine['agent']['spawn']>[0])
  await clock.advance(POLL_MS * 3)
  expect([world.asks, world.located]).toEqual([[], 0])
  expect(await typed($, '')).toContain('/review-pane on')
  expect(await typed($, 'on')).toContain('/reload-plugins')
  expect(file in world.files).toBe(false)
  // As a reload does, which runs the start of the session anew.
  await start()
  expect(world.tools.length).toBe(5)
  expect(await typed($, 'off')).toContain('No review is deleted')
  expect(file in world.files).toBe(true)
  expect(`${ROOT}/.adversarial-review/${OLD_RUN}/run.json` in world.files).toBe(true)
})
