import { expect, mock, test } from 'claude-code/testing'
import type { Engine } from 'claude-code/testing'
import type { On } from 'claude-code'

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
  cwd: string
  draft: string
  // Why the prompt box takes no text, when it does not.
  busy: boolean
  // Set when the command cannot be run.
  isRefused: boolean
  // How often the review was asked for, refused or not.
  asked: number
  ran: string[]
  filled: string[]
  toasts: string[]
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
  draft: '',
  busy: false,
  isRefused: false,
  asked: 0,
  ran: [],
  filled: [],
  toasts: [],
  ...part,
})

const run = (id: string, state: string, target = 'path'): Record<string, string> => ({
  [`${ROOT}/.adversarial-review/${id}/run.json`]: JSON.stringify({ run_id: id, state, target, review: 'blind' }),
  [`${ROOT}/.adversarial-review/${id}/findings.jsonl`]: '',
  [`${ROOT}/.adversarial-review/${id}/checks.jsonl`]: '',
  [`${ROOT}/.adversarial-review/current`]: `${id}\n`,
})

/** Stands in the disk, git, the prompt box and the commands. */
function stand(on: On, world: World) {
  const clock = mock.clock(on)
  mock.env(on, { HOME: '/home/pat' })
  const under = (folder: string) => Object.keys(world.files).filter(path => path.startsWith(`${folder}/`))
  on('session.start', (_$, e) => ({ cwd: e.cwd }))
  on('session.cwd', () => ({ value: world.cwd }))
  on('command.register', () => ({ value: { command: 'review-pane' } }))
  on('command.run', { command: REVIEW }, (_$, e) => {
    world.asked += 1
    if (world.isRefused) throw new Error('unknown command')
    world.ran.push(e.args)
    return {}
  })
  on('ui.open', () => ({ value: { isPlaced: true } }))
  on('ui.focus', { plugin: '*' }, () => ({}))
  on('ui.status', () => ({ value: undefined }))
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
  on('fs.exists', (_$, e) => ({ value: e.path in world.files || under(e.path).length > 0 }))
  on('fs.stat', (_$, e) => ({ value: { kind: 'dir', size: 0, mtimeMs: 0, isLink: false, realPath: e.path.replace('/link/', '/work/') } }))
  on('fs.read', (_$, e) => {
    // The shipped configuration, wherever the test kit keeps the plugin.
    if (e.path.endsWith('/skills/adversarial-review/config.toml')) {
      return { value: '[path]\nbuild_folders = ["node_modules"]\n' }
    }
    const text = world.files[e.path]
    return text === undefined ? { deny: `ENOENT ${e.path}` } : { value: text }
  })
  on('fs.list', (_$, e) => {
    const folder = e.path ?? world.cwd
    if (world.locked.includes(folder)) return { deny: 'EACCES' }
    const kinds = new Map<string, 'file' | 'dir'>()
    for (const path of under(folder)) {
      const [name = '', ...rest] = path.slice(folder.length + 1).split('/')
      kinds.set(name, rest.length > 0 ? 'dir' : 'file')
    }
    return { value: [...kinds].map(([name, kind]) => ({ name, kind, size: 0, mtimeMs: 0, isLink: false })) }
  })
  on('process.run', (_$, e) => {
    const said = (exitCode: number, stdout = '') => ({
      value: { exitCode, stdout, stderr: '', isStdoutTruncated: false, isStderrTruncated: false },
    })
    if (e.argv[0] !== 'git' || !world.isGit) return said(128)
    if (e.argv.includes('--show-toplevel')) return said(0, `${ROOT}\n`)
    const ignored = (e.init?.stdin ?? '').split('\0').filter(path => path.endsWith('.log'))
    return ignored.length > 0 ? said(0, `${ignored.join('\0')}\0`) : said(1)
  })
  return clock
}

/** Starts the session, types /review-pane, and shows the pane. */
async function open($: Engine) {
  await $.session.start({ cwd: ROOT, surface: 'terminal', isInteractive: true })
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
  // One review at a time: nothing here may start another over it.
  expect((await labels(ui)).includes('new review')).toBe(false)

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

  // Looking back at an older run is no way to start a second review.
  await ui.press({ key: 'runs' })
  await ui.press({ key: older })
  expect(await shows(ui, `Run ${older}`)).toBe(true)
  expect((await labels(ui)).includes('new review')).toBe(false)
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

test('a finding that cannot be read is announced', async ($, on) => {
  const files = { ...project().files, ...run(OLD_RUN, 'complete') }
  files[`${ROOT}/.adversarial-review/${OLD_RUN}/findings.jsonl`] = '{"id": "\\d"}\n'
  stand(on, project({ files }))
  const ui = await open($)
  expect(await shows(ui, '1 finding could not be read')).toBe(true)
})
