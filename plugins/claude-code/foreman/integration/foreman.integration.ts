/**
 * The plugin's own code with the real program: what the hooks tell it and what
 * Claude calls the tools with, by the schemas it is given. Run with
 * `node --test integration/foreman.integration.ts`, after `cargo build` in
 * `foreman/` at the top of the repository; `FOREMAN_PROGRAM` names another
 * build.
 */
import { after, assert, execFile, execFileSync, existsSync, fileURLToPath, holdDatabase, join, mkdtempSync, realpathSync, rmSync, test, tmpdir, writeFileSync } from 'testing'

import { TooOld, programOf } from '../hooks/program.ts'
import type { Ask, CommandResult } from '../hooks/program.ts'
import { TOOLS } from '../hooks/tools.ts'
import type { ToolName } from '../hooks/tools.ts'
import { Watch } from '../hooks/watch.ts'
import type { Told } from '../hooks/watch.ts'

const BUILD =
  process.env.FOREMAN_PROGRAM ??
  fileURLToPath(new URL(`../../../../foreman/target/debug/foreman${process.platform === 'win32' ? '.exe' : ''}`, import.meta.url))
if (!existsSync(BUILD)) throw new Error(`There is no ${BUILD}: run \`cargo build\` in foreman/ first.`)

const folders: string[] = []
after(() => folders.forEach(folder => rmSync(folder, { recursive: true, force: true, maxRetries: 5 })))

const folder = (name: string): string => {
  const made = realpathSync(mkdtempSync(join(tmpdir(), name)))
  folders.push(made)

  return made
}

/** A repository with a branch, a home, and a session in it. */
function desk() {
  const [root, home] = [folder('a project '), folder('a home ')]
  const git = (...words: string[]) =>
    execFileSync('git', ['-C', root, '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', '-c', 'core.autocrlf=false', ...words], { encoding: 'utf8' }).trim()
  git('init', '-q', '-b', 'main')
  git('commit', '-q', '--allow-empty', '-m', 'first')
  git('branch', 'side')
  const program = programOf(
    (words, input) =>
      new Promise<CommandResult>(resolve => {
        const child = execFile(BUILD, [...words], { env: { ...process.env, HOME: home, USERPROFILE: home } }, (error, stdout, stderr) =>
          // A number where it ran and failed, and a word where it did not run.
          resolve({ exitCode: error === null ? 0 : typeof error.code === 'number' ? error.code : 1, stdout, stderr }),
        )
        child.stdin?.end(input)
      }),
  )
  const ask = (what: Ask, more: Record<string, unknown> = {}, session = 'one') =>
    program(what, { session, folder: root, tokens: 410_000, window: 1_000_000, ...more })
  const call = async (tool: ToolName, input: Record<string, unknown>) => ((await ask('tool', { tool, input })) as { text: string }).text

  return { root, home, git, ask, call }
}

type Field = { type?: string; enum?: readonly string[]; items?: Field; properties?: Record<string, Field> }
type Schema = { properties: Record<string, Field> }
const schemaOf = (name: ToolName): Schema => TOOLS.find(tool => tool.name === name)?.inputSchema as Schema

/** Something that a schema allows for a field. */
const sample = (field: Field): unknown => {
  if (field.items !== undefined) return [sample(field.items)]
  // Of a thing with fields each has to be known.
  if (field.properties !== undefined) return Object.fromEntries(Object.entries(field.properties).map(([name, of]) => [name, sample(of)]))

  return field.enum?.[0] ?? { string: 'x', integer: 1, boolean: true, array: ['x'], object: {} }[field.type ?? 'string']
}

test('every field and every action that a tool names is one the program knows', async () => {
  const { call } = desk()
  for (const name of ['state', 'piece', 'follow_up', 'plan'] as const) {
    const { properties } = schemaOf(name)
    for (const [field, of] of Object.entries(properties)) {
      await call(name, { ...(name === 'state' ? {} : { action: 'none' }), [field]: sample(of) }).catch((error: Error) => assert.doesNotMatch(error.message, /not understood/, `${name}.${field}`))
    }
    for (const action of properties['action']?.enum ?? []) {
      await call(name, { action }).catch((error: Error) => assert.doesNotMatch(error.message, /action is/, `${name} ${action}`))
    }
    await assert.rejects(call(name, { action: 'none', nonsense: 1 }), /not understood/)
  }
})

test('all that the plugin tells of agents is understood', async () => {
  const { ask, call } = desk()
  await call('piece', { action: 'start', name: 'Side', branch: 'side' })
  const watch = new Watch()
  watch.began('a', 0)
  const listed = (tokenCount: number, taskStatus: string) => [{ id: 'a', description: '', cwd: '/', tokenCount, taskStatus }]
  const all: Told[] = [{ what: 'began', id: 'a', title: 'Do it', task: 'W-01', model: 'opus', folder: '/none', kind: 'foreman:worker-120k', reserve: 33_000 }, ...watch.look(listed(5, 'running'), 60_000), { what: 'waits', id: 'a' }, { what: 'compacted', id: 'a', before: 118_000 }, { what: 'sizes', sizes: [{ id: 'a', tokens: 5, window: 10 }] }, { what: 'transcript', id: 'a', path: '/t' }]
  assert.deepEqual(await ask('agents', { told: all }), { orchestrates: true })
  assert.match(await call('state', {}), /1 agent at work/)
  assert.match(((await ask('agent_compacting', { id: 'a' })) as { text: string }).text, /piece W-01, Side/)
  assert.match(((await ask('compacting', { agent: 'a', keep: 'the rule' })) as { text: string }).text, /kept for "Do it"/)
  watch.ended('a')
  await ask('agents', { told: [{ what: 'ended', id: 'a', how: 'completed', has_reported: true }] })
  assert.match(await call('state', {}), /no agents at work/)
  watch.look(listed(9, 'running'), 70_000)
  const woke = watch.look(listed(12, 'running'), 80_000)
  assert.deepEqual(woke, [{ what: 'woke', id: 'a' }])
  await ask('agents', { told: woke })
  assert.match(await call('state', {}), /1 agent at work/)
  await ask('agents', { told: watch.look(listed(12, 'killed'), 90_000) })
  assert.match(await call('state', {}), /no agents at work/)
})

test('a session is told its size, compacted, and its work taken over', async () => {
  const { ask, call } = desk()
  await call('piece', { action: 'start', name: 'Side', branch: 'side' })
  const tick = (await ask('tick', { is_start: false })) as { orchestrates: boolean; news: string[]; size?: string }
  assert.equal(tick.orchestrates, true)
  assert.match(tick.size ?? '', /410k of 1M/)
  assert.match(((await ask('compacting', { keep: 'my rules' })) as { text: string }).text, /end it now/)
  for (const trigger of ['auto', 'manual', 'plugin']) {
    assert.match(((await ask('compacted', { trigger })) as { text: string }).text, /W-01 Side/)
  }
  assert.match(((await ask('take', { which: '' }, 'two')) as { text: string }).text, /  one · /)
  const taken = (await ask('take', { which: 'one yes' }, 'two')) as { prompt: string }
  assert.match(taken.prompt, /my rules/)
  assert.match(((await ask('tick')) as { news: string[] }).news[0] ?? '', /another session/)
  assert.equal(((await ask('turn', { is_on: false }, 'two')) as { text: string }).text.includes('open pieces'), true)
  assert.equal(await ask('ended', {}, 'two'), null)
})

test('the copy for the terminal is put in place and runs', async () => {
  const { ask } = desk()
  assert.equal(await ask('install', { is_update: true }), null)
  const copy = (await ask('install', { is_update: false })) as { path: string; version: string }
  assert.equal(execFileSync(copy.path, ['--version'], { encoding: 'utf8' }).trim(), `foreman ${copy.version}`)
  // A session that brings it up to date leaves it as it is.
  writeFileSync(join(folder('other '), 'x'), '')
  assert.deepEqual(await ask('install', { is_update: true }), copy)
})

// The program says it by a number and the plugin reads that number: each side's
// own tests would pass with another one on either.
test('a record that is too new is told apart from every other failure', async () => {
  const { home, ask, call } = desk()
  await call('piece', { action: 'start', name: 'Side', branch: 'side' })
  await assert.rejects(call('piece', { action: 'none' }), (error: Error) => !(error instanceof TooOld))
  holdDatabase(join(home, '.claude', 'foreman', 'foreman.db'), 'PRAGMA user_version = 99; PRAGMA application_id = 99;').close()
  for (const what of ['tick', 'cost', 'agents'] as const) {
    await assert.rejects(ask(what, { told: [] }), (error: Error) => error instanceof TooOld)
  }
  await assert.rejects(call('state', {}), (error: Error) => error instanceof TooOld)
})
