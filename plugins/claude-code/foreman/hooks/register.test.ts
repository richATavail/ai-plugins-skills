import { describe, expect, mock, test } from 'claude-code/testing'
import type { Engine } from 'claude-code/testing'
import type { On } from 'claude-code'

import { terminalWords } from './terminal.ts'

/** The hooks, over a session held in memory and a stand-in for the program. */

const ROOT = '/work/app'
const TICK_MS = 5000
const WAIT = 'This agent has not reported yet: it is waiting on its own background work and will deliver its report through SubagentHandback when that finishes.\n'

/** What a compaction leaves: at least one message. */
const SUMMARY = { role: 'user' as const, text: 'the summary', toolUses: [] }

/** The session, and what the plugin did to it. */
type World = {
  // What its environment says besides.
  env?: Record<string, string>
  machine: { sysname: string; machine: string }
  // What the program was asked, and how it answers; a thrown error is its refusal, with exit code 1 or its own.
  asks: { what: string; given: Record<string, unknown> }[]
  answer: (what: string, given: Record<string, unknown>) => unknown
  // Whether Claude Code does not say which agents there are.
  isListLost?: boolean
  /** Whether a prompt fails, and is not refused. */
  isPromptLost?: boolean
  // The prompts that went in, and why none does, when none does.
  prompts: string[]
  // What was added to the conversation of an agent, or of the session, and why that fails.
  appended: { to: string | undefined; text: string }[]
  refusal: string | null
  // What such an addition waits for before it is in.
  hold?: Promise<void>
  drop: string | null
  // What each compaction was to keep, and how one ends.
  compacted: (string | undefined)[]
  compact: () => { skip: string } | { messages: (typeof SUMMARY)[] }
  agents: { id: string; tokenCount: number; taskStatus: string; status?: string; contextWindowSize?: number; cost?: { usd: number } }[]
  // The tasks that agents were started with.
  spawned: string[]
  // The session that the process is at.
  session: string
  tokens: number
  // The window that it is compacted by.
  window: number
  limits: { kind: string; percentUsed: number; resetsAt?: string }[]
  // What the session has cost, in dollars, and what the person was shown.
  usd?: number
  toasts: string[]
  // The lines that stay in the transcript.
  lines: string[]
  tools: string[]
  // The types of agent that are offered, with their windows.
  workers: { name: string; at?: number }[]
}

const world = (part: Partial<World> = {}): World => ({
  machine: { sysname: 'Darwin', machine: 'arm64' },
  asks: [],
  answer: what => ({ tick: { orchestrates: true, news: [] }, agents: { orchestrates: true }, compacted: { text: 'THE PAGE' } })[what] ?? { text: `${what} done` },
  prompts: [],
  appended: [],
  refusal: null,
  drop: null,
  compacted: [],
  compact: () => ({ messages: [SUMMARY] }),
  agents: [],
  spawned: [],
  session: 'chat-1',
  tokens: 410_000,
  window: 1_000_000,
  limits: [],
  toasts: [],
  lines: [],
  tools: [],
  workers: [],
  ...part,
})

/** Stands in the session and the program. */
function stand(on: On, it: World) {
  const clock = mock.clock(on)
  mock.env(on, { HOME: '/home/pat', ...it.env })
  on('session.machine', () => ({ value: { ...it.machine, release: '1', packageManagers: [], runtimes: [] } }))
  on('session.start', (_$, e) => ({ cwd: e.cwd }))
  on('session.end', (_$, e) => ({ sessionId: e.sessionId }))
  on('session.id', () => ({ value: it.session }))
  on('session.root', () => ({ value: ROOT }))
  on('session.usage', () => ({ value: { startedAt: 0, context: { tokens: it.tokens, window: 1_000_000, breakdown: { isAutoCompactEnabled: true, autoCompactThreshold: it.window - 33_000, rawMaxTokens: it.window, autocompactSource: it.window === 1_000_000 ? 'model-default' : 'settings' } as never }, rateLimits: it.limits, ...(it.usd === undefined ? {} : { cost: { usd: it.usd } }) } }))
  on('ui.toast', (_$, e) => {
    it.toasts.push(e.text)
    return { value: undefined } as never
  })
  on('agent.register', (_$, e) => {
    it.workers.push({ name: e.name, at: e.autoCompactWindow })
    return { value: { agent: `foreman:${e.name}` } } as never
  })
  on('tool.register', (_$, e) => {
    it.tools.push(`${e.name}${e.isDeferred === true ? ', when needed' : ''}`)
    return { value: { tool: `mcp__foreman__${e.name}` } }
  })
  on('command.register', (_$, e) => ({ value: { command: e.name } }))
  on('ui.log', (_$, e) => {
    if (e.to !== 'debug') it.lines.push(e.text)
    return { value: undefined } as never
  })
  on('fs.exists', () => ({ value: false }))
  on('turn.start', (_$, e) => ({ turnId: e.turnId }))
  on('turn.complete', (_$, e) => ({ text: e.answer }))
  on('classic.Stop', () => ({}) as never)
  on('classic.StopFailure', () => ({}) as never)
  on('agent.spawn', (_$, e) => {
    it.spawned.push(e.prompt)
    return { model: 'claude-opus-5-6', agentId: 'a1' }
  })
  on('agent.report', (_$, e) => ({ text: e.text }))
  on('agent.list', () => {
    if (it.isListLost === true) throw new Error('no list')
    return { value: it.agents.map(agent => ({ ...agent, description: 'x', cwd: `${ROOT}-side`, type: 'general-purpose' })) as never }
  })
  on('session.compact', (_$, e) => {
    it.compacted.push(e.instructions)
    return it.compact()
  })
  on('prompt.submit', (_$, e) => {
    if (it.isPromptLost === true) throw new Error('no prompt')
    if (it.drop !== null) return { drop: it.drop }
    it.prompts.push([e.text, ...(e.context ?? [])].join(' + '))
    return { text: e.text }
  })
  on('session.append', async (_$, e, next) => {
    if (it.refusal !== null) return { deny: it.refusal }
    const [part] = (e.message as { content: { text: string }[] }).content
    it.appended.push({ to: e.agentId, text: part?.text ?? '' })
    await it.hold
    return next(e)
  })
  on('process.run', async (_$, e) => {
    const [, , what = ''] = e.argv
    const given = JSON.parse(e.init?.stdin ?? '{}') as Record<string, unknown>
    it.asks.push({ what, given })
    const said = (exitCode: number, stdout: string, stderr = '') => ({ value: { exitCode, stdout, stderr, isStdoutTruncated: false, isStderrTruncated: false } })
    try {
      return said(0, JSON.stringify(await it.answer(what, given)))
    } catch (error) {
      return said((error as { exitCode?: number }).exitCode ?? 1, '', `foreman: ${(error as Error).message}\n`)
    }
  })
  return clock
}

const start = ($: Engine) => $.session.start({ cwd: ROOT, surface: 'terminal', isInteractive: true })
const typed = ($: Engine, command: string, args = '') =>
  $.command.run({ command, args, origin: { kind: 'composer' }, presentation: { isFullscreen: false, columns: 80 } })
const report = ($: Engine, status: 'completed' | 'failed' | 'stopped', text: string, parentAgentId?: string) =>
  $.agent.report({ agentId: 'a1', subagentType: 'general-purpose', provider: { plugin: 'engine', tier: 'core' }, status, text, ...(parentAgentId === undefined ? {} : { parentAgentId }) })
const turn = async ($: Engine, agentId?: string) => {
  const whose = agentId === undefined ? {} : { agentId }
  await $.turn.start({ turnId: 't', ...whose } as never)
  return () => $.turn.complete({ turnId: 't', answer: 'ok', durationMs: 1, isAborted: false, reason: 'answer', ...whose } as never)
}
/** What the program says of a record that is newer than it. */
const tooOld = (): never => {
  throw Object.assign(new Error("foreman's record has schema 99"), { exitCode: 3 })
}
/** What the program was told of agents. */
const told = (it: World) => it.asks.filter(({ what }) => what === 'agents').flatMap(({ given }) => given['told'] as { what: string }[])

test('Claude gets its tools, of which only the state is always there', async ($, on) => {
  const it = world()
  stand(on, it)
  await start($)
  expect(it.tools).toEqual(['state', 'piece, when needed', 'follow_up, when needed', 'plan, when needed', 'worker, when needed', 'compact, when needed'])
})

test('a call goes to the program with who asks, and its refusal comes back as it is', async ($, on) => {
  const it = world({
    answer: (what, given) => {
      if (what === 'tool' && given['tool'] === 'piece') throw new Error('give the piece a name')
      return what === 'tick' ? { orchestrates: false, news: [] } : { text: 'the page' }
    },
  })
  stand(on, it)
  await start($)
  const state = await $.tool.call({ tool: 'mcp__foreman__state', piece: 'W-1', agentId: 'a7' } as never)
  expect(state.result as unknown).toBe('the page')
  const { given } = it.asks.find(({ what }) => what === 'tool') ?? { given: {} }
  expect(given).toEqual({ session: 'chat-1', folder: ROOT, tokens: 410_000, window: 1_000_000, tool: 'state', input: { piece: 'W-1' }, agent: 'a7' })
  const refused = await $.tool.call({ tool: 'mcp__foreman__piece', action: 'start' } as never)
  expect(refused.deny).toBe('give the piece a name')
})

test('a piece that is to go by itself takes along how its workers work', async ($, on) => {
  const it = world({ answer: what => (what === 'tick' ? { orchestrates: false, news: [] } : { text: 'W-1 is started' }) })
  stand(on, it)
  await start($)
  await $.tool.call({ tool: 'mcp__foreman__piece', action: 'start', task: 'Build it.' } as never)
  await $.tool.call({ tool: 'mcp__foreman__piece', action: 'start' } as never)
  const inputs = it.asks.filter(({ what }) => what === 'tool').map(({ given }) => given['input'] as Record<string, unknown>)
  expect(inputs.map(({ prompt }) => typeof prompt)).toEqual(['string', 'undefined'])
})

test('a session that coordinates nothing has nothing held back, added or asked', async ($, on) => {
  const it = world({ answer: () => ({ orchestrates: false, news: [] }) })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  const before = it.asks.length
  await clock.advance(20 * TICK_MS)
  expect(it.asks.length).toBe(before)
  expect((await report($, 'completed', WAIT)).text).toBe(WAIT)
  await $.agent.spawn({ prompt: 'x', description: 'x' } as never)
  const compacted = await $.session.compact({ trigger: 'auto', messages: [SUMMARY] } as never)
  expect(compacted.messages?.length).toBe(1)
  expect(told(it)).toEqual([])
})

test('a session whose work is all finished is still asked now and then', async ($, on) => {
  // The person flags what has landed, and may give it the work of another.
  let news: string[] = []
  const it = world({ answer: () => ({ orchestrates: false, is_known: true, news }) })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  const before = it.asks.length
  news = ['The person flagged W-04']
  await clock.advance(11 * TICK_MS)
  expect(it.asks.length - before).toBeLessThan(3)
  await clock.advance(3 * TICK_MS)
  expect(it.prompts[0]).toBe('The person flagged W-04')
})

test('an empty wait is held back, and every other word of an agent gets through', async ($, on) => {
  const it = world()
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  expect((await report($, 'completed', WAIT)).consumed).toBeDefined()
  for (const [status, text] of [['completed', 'REPORT'], ['failed', WAIT], ['stopped', ''], ['completed', `${WAIT}but look at this`]] as const) {
    const got = await report($, status, text)
    expect([got.consumed, got.text]).toEqual([undefined, text])
  }
  // One that waits for an agent of its own has its own way with it.
  expect((await report($, 'completed', WAIT, 'parent')).consumed).toBeUndefined()
  expect(told(it).map(({ what }) => what)).toEqual(['waits', 'ended', 'ended', 'ended', 'ended', 'waits'])
})

test('an agent that says something and still waits is not over', async ($, on) => {
  const it = world({ agents: [{ id: 'a1', tokenCount: 0, taskStatus: 'completed', status: 'waiting' }] })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  const got = await report($, 'completed', 'The tests run; I report once they are done.')
  expect(got.text).toBe('The tests run; I report once they are done.')
  expect(told(it).map(({ what }) => what)).toEqual(['began', 'waits', 'waits'])
  // It was there before anybody followed it, and is not told of as new.
  expect(told(it)[0]).toMatchObject({ id: 'a1', is_there: true, kind: 'general-purpose' })
})

test('what waits to be told goes with whatever prompt comes first, and in no turn of its own then', async ($, on) => {
  let news: string[] = []
  const it = world({ answer: () => ({ orchestrates: true, news }) })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  const end = await turn($)
  news = ['You were compacted.']
  await clock.advance(TICK_MS)
  news = []
  expect(it.prompts).toEqual([])
  await $.prompt.submit({ text: 'an answer', wait: false, origin: { kind: 'composer' } })
  expect(it.prompts).toEqual(['an answer + You were compacted.'])
  await end()
  await clock.advance(TICK_MS)
  expect(it.prompts.length).toBe(1)
})

test('after a reload the agents at work are named at once, and followed', async ($, on) => {
  const it = world({ agents: [{ id: 'a1', tokenCount: 9, taskStatus: 'running', status: 'running' }, { id: 'a2', tokenCount: 9, taskStatus: 'completed', status: 'completed' }] })
  const clock = stand(on, it)
  await start($)
  await clock.advance(1)
  const first = it.asks.find(({ what }) => what === 'tick')
  expect(first?.given).toMatchObject({ is_start: true, agents: ['a1'] })
  expect(told(it)).toMatchObject([{ what: 'began', id: 'a1' }])
})

test('what is known of the limits of the subscription is told', async ($, on) => {
  const limits = [{ kind: 'five_hour', percentUsed: 62.5, resetsAt: '2026-12-27T18:40:00Z' }]
  const it = world({ limits })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  expect(it.asks.at(-1)?.given['limits']).toEqual(limits)
})

test('what a session costs is counted at the end of a turn though it coordinates nothing', async ($, on) => {
  const it = world({ usd: 0, answer: what => (what === 'cost' ? { toast: 'Your budget is reached' } : { orchestrates: false, news: [] }) })
  const clock = stand(on, it)
  // It is not waited for, so that no turn ends later for it.
  const oneTurn = async () => {
    await (await turn($))()
    await clock.advance(1)
  }
  await start($)
  await oneTurn()
  expect(it.asks.some(({ what }) => what === 'cost')).toBe(false)
  it.usd = 1.5
  await oneTurn()
  expect(it.asks.at(-1)).toMatchObject({ what: 'cost', given: { cost: { usd: 1.5, since: 0 } } })
  expect(it.toasts).toEqual(['Your budget is reached'])
  // With a subscription the same amount is no charge.
  const before = it.asks.length
  Object.assign(it, { usd: 2, limits: [{ kind: 'seven_day', percentUsed: 3 }] })
  await oneTurn()
  expect(it.asks.length).toBe(before)
})

test('what an agent costs after the last answer is counted, and what is at work when the chat ends', async ($, on) => {
  const it = world({ usd: 0, answer: () => ({ orchestrates: false, news: [] }) })
  const clock = stand(on, it)
  const costs = () => it.asks.filter(({ what }) => what === 'cost').map(({ given }) => (given['cost'] as { usd: number }).usd)
  await start($)
  await clock.advance(1)
  it.usd = 1
  await (await turn($))()
  await clock.advance(1)
  it.usd = 2.5
  await (await turn($, 'a1'))()
  await clock.advance(1)
  expect(costs()).toEqual([1, 2.5])
  it.usd = 3
  await $.session.end({ reason: 'prompt_input_exit', sessionId: 's1', resume: {} } as never)
  expect(costs()).toEqual([1, 2.5, 3])
})

test('what agents cost is told only where somebody pays it', async ($, on) => {
  const it = world({ usd: 0, agents: [{ id: 'a1', tokenCount: 10, taskStatus: 'running', status: 'running', cost: { usd: 0.25 } }] })
  const clock = stand(on, it)
  await start($)
  await clock.advance(2 * TICK_MS)
  expect(told(it).some(({ what }) => what === 'costs')).toBe(false)
  it.usd = 0.4
  await clock.advance(3 * TICK_MS)
  expect(told(it).filter(({ what }) => what === 'costs')).toEqual([{ what: 'costs', costs: [{ id: 'a1', usd: 0.25 }] }])
})

test('the size is told against the window that the person set', async ($, on) => {
  const it = world({ window: 800_000 })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  expect(it.asks.at(-1)?.given['window']).toBe(800_000)
  await $.agent.spawn({ prompt: 'x', description: 'x' } as never)
  expect(told(it).at(-1)).toMatchObject({ window: 800_000, reserve: 33_000 })
})

test('a report gets through though the program fails', async ($, on) => {
  const it = world({
    answer: what => {
      if (what === 'agents') throw new Error('no')
      return { orchestrates: true, news: [] }
    },
  })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  expect((await report($, 'completed', 'REPORT')).text).toBe('REPORT')
})

test('the end of an agent is told again until the program takes it, and in its order', async ($, on) => {
  let isBusy = false
  const it = world({
    answer: what => {
      if (what === 'agents' && isBusy) throw new Error('the record is locked')
      return what === 'agents' || what === 'tick' ? { orchestrates: true, news: [] } : { text: '' }
    },
  })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  isBusy = true
  await report($, 'completed', 'All is mended.')
  isBusy = false
  it.asks.length = 0
  await clock.advance(TICK_MS)
  expect(told(it)).toEqual([expect.objectContaining({ what: 'ended', id: 'a1', report: 'All is mended.' })])
  it.asks.length = 0
  await clock.advance(TICK_MS)
  expect(told(it)).toEqual([])
})

test('an agent is told of with its folder, and when it is stopped', async ($, on) => {
  const it = world({ agents: [{ id: 'a1', tokenCount: 0, taskStatus: 'running' }] })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  await $.agent.spawn({ prompt: 'You work on W-01', description: 'Write it', model: 'opus' } as never)
  expect(told(it)).toEqual([{ what: 'began', id: 'a1', title: 'Write it', task: 'You work on W-01', model: 'opus', folder: `${ROOT}-side`, kind: 'general-purpose', reserve: 33_000 }])
  it.agents = [{ id: 'a1', tokenCount: 0, taskStatus: 'killed' }]
  await clock.advance(TICK_MS)
  expect(told(it).at(-1)).toEqual({ what: 'ended', id: 'a1', how: 'stopped', has_reported: false })
})

test('workers are there from the start, by where they compact, and seen once the session coordinates work', async ($, on) => {
  let orchestrates = false
  const it = world({ answer: (what, given) => (what === 'tick' ? { orchestrates, news: [], workers: given['is_start'] === true || orchestrates ? [67, 120] : null } : { text: 'W-01 is started' }) })
  const clock = stand(on, it)
  on('agent.offer', () => ({ isOffered: true }))
  await start($)
  await clock.advance(TICK_MS)
  expect(it.workers).toEqual([{ name: 'worker-67k', at: 100_000 }, { name: 'worker-120k', at: 153_000 }])
  const isSeen = async (plugin: string) =>
    (await $.agent.offer({ agent: `${plugin}:worker-67k`, description: 'x', source: 'plugin', provider: { plugin: `${plugin}@plugins-skills`, tier: 'user' } } as never)).isOffered
  expect([await isSeen('foreman'), await isSeen('other')]).toEqual([false, true])
  // With its first piece, in the same turn.
  orchestrates = true
  await $.tool.call({ tool: 'mcp__foreman__piece', action: 'start', name: 'x' } as never)
  expect(await isSeen('foreman')).toBe(true)
  await clock.advance(TICK_MS)
  expect(it.workers.length).toBe(2)
})

test('an agent is compacted with words on what to keep, and at any rate', async ($, on) => {
  let isBroken = false
  const it = world({
    answer: what => {
      if (what === 'agent_compacting' && isBroken) throw new Error('the record is locked')
      return what === 'tick' || what === 'agents' ? { orchestrates: true, news: [] } : { text: 'Keep the task.' }
    },
  })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  const compact = (more: Record<string, unknown> = {}) => $.session.compact({ trigger: 'auto', agentId: 'a1', messages: [SUMMARY], ...more } as never)
  await compact()
  await compact({ instructions: 'Be short.' })
  isBroken = true
  await compact()
  expect(it.compacted).toEqual(['Keep the task.', 'Be short.\n\nKeep the task.', undefined])
})

/** A session with an agent at work, to which the program has something to say once. */
const reminding = (part: Partial<World> = {}): World => {
  let remind = [{ id: 'a1', text: 'foreman: 72% full' }]
  const answer = (what: string) => {
    const now = remind
    if (what === 'tick') remind = []
    return what === 'tick' ? { orchestrates: true, news: [], remind: now } : { orchestrates: true, text: '' }
  }

  return world({ agents: [{ id: 'a1', tokenCount: 144_000, taskStatus: 'running', status: 'running' }], answer, ...part })
}

test('an agent is reminded in its own conversation, and the session gets no turn by it', async ($, on) => {
  const it = reminding()
  const clock = stand(on, it)
  await start($)
  await clock.advance(3 * TICK_MS)
  expect(it.appended).toEqual([{ to: 'a1', text: 'foreman: 72% full' }])
  expect(it.prompts).toEqual([])
})

test('a reminder that does not go in is tried again', async ($, on) => {
  const it = reminding({ refusal: 'no running loop' })
  const clock = stand(on, it)
  await start($)
  await clock.advance(3 * TICK_MS)
  expect([it.appended, it.prompts]).toEqual([[], []])
  it.refusal = null
  await clock.advance(2 * TICK_MS)
  expect(it.appended.length).toBe(1)
})

test('a reminder that is still going in is not sent again', async ($, on) => {
  let letIn = () => {}
  const it = reminding({ hold: new Promise(resolve => (letIn = resolve)) })
  const clock = stand(on, it)
  await start($)
  await clock.advance(4 * TICK_MS)
  expect(it.appended.length).toBe(1)
  letIn()
  await clock.advance(2 * TICK_MS)
  expect(it.appended.length).toBe(1)
})

test('a reminder of a look that began before its agent was compacted is dropped, and that of a later look counts', async ($, on) => {
  let isHeld = false
  let answerLook: (value: unknown) => void = () => {}
  const said = (text: string) => ({ orchestrates: true, news: [], remind: [{ id: 'a1', text }] })
  const it = reminding({
    answer: what => {
      if (what !== 'tick') return { orchestrates: true, text: '' }
      return isHeld ? new Promise(resolve => (answerLook = resolve)) : { orchestrates: true, news: [] }
    },
  })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  isHeld = true
  it.asks.length = 0
  await clock.advance(TICK_MS)
  expect(it.asks.map(({ what }) => what)).toContain('tick')
  await $.session.compact({ trigger: 'auto', agentId: 'a1', messages: [SUMMARY] } as never)
  answerLook(said('of before'))
  // The next look begins, and waits for its answer.
  await clock.advance(TICK_MS)
  expect(it.appended).toEqual([])
  answerLook(said('of after'))
  await clock.advance(TICK_MS)
  expect(it.appended).toEqual([{ to: 'a1', text: 'of after' }])
})

for (const [whose, words, workflow, count] of [
  ['with words of foreman', 'Keep notes.', undefined, 1],
  ['of a workflow', 'Keep notes.', { runId: 'w1' }, 0],
  ['that nothing could be added to', null, undefined, 0],
] as const) {
  test(`an agent ${whose} is reminded ${count} times`, async ($, on) => {
    const it = world()
    let remind: { id: string; text: string }[] = []
    it.answer = what => (what === 'tick' ? { orchestrates: true, news: [], remind: remind.splice(0) } : { orchestrates: true, text: what === 'starting' ? words : '' })
    const clock = stand(on, it)
    await start($)
    await clock.advance(TICK_MS)
    it.agents = [{ id: 'a1', tokenCount: 144_000, taskStatus: 'running', status: 'running' }]
    await $.agent.spawn({ prompt: 'W-01', description: 'x', ...(workflow === undefined ? {} : { workflow }) } as never)
    expect(told(it)[0]).toMatchObject({ what: 'began', id: 'a1' })
    remind = [{ id: 'a1', text: 'foreman: 72% full' }]
    await clock.advance(2 * TICK_MS)
    expect([remind.length, it.appended.length]).toEqual([0, count])
  })
}

test('a reminder is dropped once its agent was compacted, has ended or is gone, or the chat is another', async ($, on) => {
  const it = reminding({ refusal: 'no running loop' })
  const again = it.answer
  const clock = stand(on, it)
  await start($)
  const cases: (() => unknown)[] = [
    () => $.session.compact({ trigger: 'auto', agentId: 'a1', messages: [SUMMARY] } as never),
    () => (it.agents = [{ id: 'a1', tokenCount: 144_000, taskStatus: 'completed', status: 'completed' }]),
    () => (it.agents = []),
    () => (it.session = 'chat-2'),
  ]
  for (const change of cases) {
    const agents = it.agents
    let isNew = true
    it.answer = (what, given) => {
      if (what !== 'tick' || !isNew) return again(what, given)
      isNew = false
      return { orchestrates: true, news: [], remind: [{ id: 'a1', text: 'late' }] }
    }
    it.refusal = 'no running loop'
    await clock.advance(2 * TICK_MS)
    await change()
    await clock.advance(TICK_MS)
    it.refusal = null
    it.agents = [{ id: 'a1', tokenCount: 144_000, taskStatus: 'running', status: 'running' }]
    await clock.advance(2 * TICK_MS)
    expect(it.appended).toEqual([])
    it.agents = agents
  }
})

test('whatever the program answers with a page is asked with the sizes of that moment, and without any where they cannot be had', async ($, on) => {
  const agent = { id: 'a1', tokenCount: 100_000, taskStatus: 'running', status: 'running', contextWindowSize: 200_000 }
  const it = world({ agents: [agent] })
  const clock = stand(on, it)
  await start($)
  await clock.advance(2 * TICK_MS)
  const asks: [string, () => Promise<unknown>][] = [
    ['tool', () => $.tool.call({ tool: 'mcp__foreman__state' } as never)],
    ['compacted', () => $.session.compact({ trigger: 'auto', messages: [SUMMARY] } as never)],
    ['compacting', () => $.tool.call({ tool: 'mcp__foreman__compact', agent: 'a1', keep: 'x', sizes: 'of Claude' } as never)],
    ['take', () => typed($, 'foreman', 'take 1 yes')],
    ['tick', () => clock.advance(TICK_MS)],
  ]
  const asked = async (what: string, does: () => Promise<unknown>) => {
    it.asks.length = 0
    await does()
    // No other program is started for it.
    expect(it.asks.map(ask => ask.what)).toEqual([what])
    return it.asks[0]?.given['sizes'] as unknown
  }
  for (const [what, does] of asks) {
    // Too little to be passed on by a look, and the same each time.
    it.agents = [{ ...agent, tokenCount: 104_900 }]
    expect(await asked(what, does)).toEqual([{ id: 'a1', tokens: 104_900, window: 200_000 }])
  }
  it.isListLost = true
  // A look goes by that list, and is made again once it is there.
  for (const [what, does] of asks.filter(([what]) => what !== 'tick')) expect(await asked(what, does)).toBe(undefined)
  expect((await $.tool.call({ tool: 'mcp__foreman__state' } as never)).result as unknown).toBe('tool done')
  const { messages } = (await $.session.compact({ trigger: 'auto', messages: [SUMMARY] } as never)) as { messages?: { text: string }[] }
  expect(messages?.at(-1)?.text).toBe('THE PAGE')
})

test('the size of before is not passed on once an agent was compacted', async ($, on) => {
  const agent = { id: 'a1', tokenCount: 144_000, taskStatus: 'running', status: 'running', contextWindowSize: 200_000 }
  const it = world({ agents: [agent] })
  const clock = stand(on, it)
  await start($)
  await clock.advance(2 * TICK_MS)
  // More than at the last look, and told by none.
  it.agents = [{ ...agent, tokenCount: 145_000 }]
  await $.session.compact({ trigger: 'auto', agentId: 'a1', messages: [SUMMARY] } as never)
  it.asks.length = 0
  await $.tool.call({ tool: 'mcp__foreman__state' } as never)
  expect(it.asks[0]?.given['sizes']).toEqual([])
  await clock.advance(TICK_MS)
  expect(told(it)).toEqual([])
  it.agents = [{ ...agent, tokenCount: 30_000 }]
  await clock.advance(TICK_MS)
  expect(told(it)).toEqual([{ what: 'sizes', sizes: [{ id: 'a1', tokens: 30_000, window: 200_000 }] }] as never)
})

test('words for an agent compact nobody', async ($, on) => {
  const it = world({ answer: what => (what === 'tick' ? { orchestrates: true, news: [] } : { text: 'kept', is_for_agent: true }) })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  const end = await turn($)
  const said = await $.tool.call({ tool: 'mcp__foreman__compact', keep: 'the rule', agent: 'a1' } as never)
  expect(said.result as unknown).toBe('kept')
  await end()
  await clock.advance(TICK_MS)
  expect(it.compacted).toEqual([])
})

test('the size goes with the next prompt that is no command, once', async ($, on) => {
  let size: string | null = 'Your context holds 410k.'
  const it = world({ answer: () => ({ orchestrates: true, news: [], size }) })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  size = null
  const say = (text: string) => $.prompt.submit({ text, wait: false, origin: { kind: 'composer' } })
  await say('one')
  await say('two')
  expect(it.prompts).toEqual(['one + Your context holds 410k.', 'two'])
})

test('where the app does not show what woke Claude, it is asked to say so', async ($, on) => {
  const env = { CLAUDE_CODE_ENTRYPOINT: 'sdk-ts', CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS: '1' }
  const it = world({ env, answer: () => ({ orchestrates: true, news: ['It has landed'] }) })
  const clock = stand(on, it)
  await start($)
  await clock.advance(3 * TICK_MS)
  expect(it.prompts[0]).toContain('It has landed')
  expect(it.prompts[0]).toContain('what woke you')
})

test('news that does not go in is told later, and only once', async ($, on) => {
  let news = ['The person flagged W-04']
  const it = world({ drop: 'a Stop stands', answer: () => ({ orchestrates: true, news }) })
  const clock = stand(on, it)
  await start($)
  await clock.advance(1)
  news = []
  await clock.advance(TICK_MS)
  expect(it.prompts).toEqual([])
  it.drop = null
  await clock.advance(3 * TICK_MS)
  expect(it.prompts).toEqual(['The person flagged W-04'])
})

test('news that went with a prompt that was not taken is not lost', async ($, on) => {
  let news: string[] = []
  const it = world({
    answer: what => {
      const now = what === 'tick' ? news : []
      if (what === 'tick') news = []
      return { orchestrates: true, news: now }
    },
  })
  const clock = stand(on, it)
  await start($)
  await turn($)
  news = ['a question of the person']
  await clock.advance(TICK_MS)
  it.drop = 'a Stop stands'
  const say = (text: string) => $.prompt.submit({ text, wait: false, origin: { kind: 'composer' } })
  await say('one')
  it.drop = null
  await say('two')
  await say('three')
  expect(it.prompts).toEqual(['two + a question of the person', 'three'])
})

test('the message on a job that was handed over is kept until the session has it', async ($, on) => {
  const told: unknown[] = []
  let over = [{ ids: [3, 4], text: 'THE NOTES' }]
  const it = world({
    answer: (what, given) => {
      if (what !== 'told') return { orchestrates: true, news: [], over: given['session'] === 'chat-1' ? over : [] }
      told.push(given['ids'])
      over = []

      return null
    },
  })
  const clock = stand(on, it)
  await start($)
  const end = await turn($)
  await clock.advance(TICK_MS)
  // The session changes before the turn is over, and comes back.
  it.session = 'chat-2'
  await clock.advance(2 * TICK_MS)
  await end()
  await clock.advance(1000)
  expect(it.prompts).toEqual([])
  expect(told).toEqual([])
  it.session = 'chat-1'
  await clock.advance(3 * TICK_MS)
  expect(it.prompts).toEqual(['THE NOTES'])
  expect(told).toEqual([[3, 4]])
})

test('the session is compacted after its own turn, with its words, and goes on with the page', async ($, on) => {
  const it = world()
  const clock = stand(on, it)
  await start($)
  const end = await turn($)
  await $.tool.call({ tool: 'mcp__foreman__compact', keep: 'my rules' } as never)
  // An agent's turn that ends is not the session's.
  await (await turn($, 'a1'))()
  await clock.advance(1000)
  expect(it.compacted).toEqual([])
  await end()
  await clock.advance(1000)
  expect(it.compacted).toEqual(['my rules'])
  expect(it.prompts.length).toBe(1)
  expect(it.prompts[0]).toContain('THE PAGE')
  await clock.advance(10 * TICK_MS)
  expect(it.compacted.length).toBe(1)
})

test('after a compaction the page comes first, in one turn with the news that waited', async ($, on) => {
  let news: string[] = []
  const it = world({ answer: what => (what === 'compacted' ? { text: 'THE PAGE' } : { orchestrates: true, news }) })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  const end = await turn($)
  news = ['An agent is silent.']
  await clock.advance(TICK_MS)
  news = []
  await $.tool.call({ tool: 'mcp__foreman__compact', keep: 'my rules' } as never)
  await end()
  await clock.advance(TICK_MS)
  expect(it.prompts.length).toBe(1)
  expect(it.prompts[0]).toMatch(/^You asked to be compacted[^]*THE PAGE[^]*An agent is silent\.$/)
})

describe('where Claude Code compacts no session for a plugin', () => {
  /** A session that asked to be compacted, and whose turn is over. `command` is what `/compact` does there. */
  const asked = async ($: Engine, on: On, command: (it: World, words: string) => Promise<void>, answer: World['answer'] = world().answer) => {
    const it = world({
      answer,
      compact: () => {
        // The first is the plugin's own.
        if (it.compacted.length === 1) throw new Error('not available in a headless session yet')
        return { messages: [SUMMARY] }
      },
    })
    const clock = stand(on, it)
    const ran: string[] = []
    on('command.run', { command: 'compact' }, async (_$, e) => {
      ran.push(e.args)
      await command(it, e.args)
      return {}
    })
    await start($)
    const end = await turn($)
    await $.tool.call({ tool: 'mcp__foreman__compact', keep: 'my rules' } as never)
    await end()
    await clock.advance(1000)
    return { clock, it, ran }
  }
  const compacts = ($: Engine) => async (_it: World, words: string) => {
    await $.session.compact({ trigger: 'manual', instructions: words, messages: [SUMMARY] } as never)
  }

  test('its command does it, the page comes once, and the session goes on', async ($, on) => {
    const { clock, it, ran } = await asked($, on, compacts($))
    expect(ran).toEqual(['my rules'])
    expect(it.asks.filter(({ what }) => what === 'compacted').length).toBe(1)
    expect(it.prompts.length).toBe(1)
    expect(it.prompts[0]).toContain('Go on with what you said comes next.')
    expect(it.prompts[0]).not.toContain('THE PAGE')
    await clock.advance(10 * TICK_MS)
    expect(ran.length).toBe(1)
    expect(it.prompts.length).toBe(1)
  })

  test('where that does not either, the person is to be asked to type it', async ($, on) => {
    const { it } = await asked($, on, async () => {})
    expect(it.prompts.length).toBe(1)
    expect(it.prompts[0]).toContain('You could not be compacted:')
    expect(it.prompts[0]).toContain('Ask the person to type this')
    expect(it.prompts[0]).toContain('/compact my rules')
  })

  test('and where it fails', async ($, on) => {
    const { it } = await asked($, on, async () => {
      throw new Error('no such command')
    })
    expect(it.prompts[0]).toContain('/compact my rules')
  })

  test('a compaction that a hook refused is told as that', async ($, on) => {
    const { it } = await asked($, on, async its => {
      its.compact = () => ({ skip: 'a hook of theirs' })
      await compacts($)(its, 'my rules')
    })
    expect(it.prompts[0]).toContain('You were not compacted: a hook of theirs')
  })
})

test('the size of before a compaction is not passed on after it', async ($, on) => {
  const it = world()
  const clock = stand(on, it)
  await start($)
  const last = () => it.asks.at(-1)?.given['tokens']
  await clock.advance(TICK_MS)
  expect(last()).toBe(410_000)
  await $.session.compact({ trigger: 'auto', messages: [SUMMARY] } as never)
  expect(it.asks.at(-1)?.what).toBe('compacted')
  await clock.advance(TICK_MS)
  expect(last()).toBeUndefined()
  it.tokens = 30_000
  await clock.advance(TICK_MS)
  expect(last()).toBe(30_000)
})

test('a compaction that worked is not called failed when there is no page', async ($, on) => {
  const it = world({
    answer: what => {
      if (what === 'compacted') throw new Error('database is locked')
      return { orchestrates: true, news: [], text: 'done' }
    },
  })
  const clock = stand(on, it)
  await start($)
  const end = await turn($)
  await $.tool.call({ tool: 'mcp__foreman__compact', keep: 'my rules' } as never)
  await end()
  await clock.advance(1000)
  expect(it.prompts.length).toBe(1)
  expect(it.prompts[0]).toContain('it is done')
  expect(it.prompts[0]).toContain('Call foreman')
})

test('has the first look of a session that the process changed to meanwhile', async ($, on) => {
  const it = world({
    compact: () => {
      it.session = 'chat-2'
      return { messages: [SUMMARY] }
    },
  })
  const clock = stand(on, it)
  await start($)
  const end = await turn($)
  await $.tool.call({ tool: 'mcp__foreman__compact', keep: 'my rules' } as never)
  await end()
  // Not as far as the clock's next beat, which would notice the change too.
  await clock.advance(1000)
  expect(it.compacted).toEqual(['my rules'])
  expect(it.asks.filter(({ what, given }) => what === 'tick' && given['session'] === 'chat-2').map(({ given }) => given['is_start'])).toEqual([true])
})

test('a session resumed in the same process is known again', async ($, on) => {
  const it = world({ answer: (_what, given) => ({ orchestrates: given['session'] === 'chat-2', news: [] }) })
  const clock = stand(on, it)
  await start($)
  await clock.advance(3 * TICK_MS)
  const asked = it.asks.length
  it.session = 'chat-2'
  await clock.advance(TICK_MS)
  expect(it.asks[asked]?.given['is_start']).toBe(true)
  // And from then on it is asked for.
  await clock.advance(3 * TICK_MS)
  expect(it.asks.length).toBeGreaterThan(asked + 2)
})

test('nothing of one session goes to the next', async ($, on) => {
  const it = world({
    drop: 'a Stop stands',
    answer: (what, given) =>
      what === 'tick' && given['session'] === 'chat-1' ? { orchestrates: true, news: ['for chat-1'], size: 'big' } : { orchestrates: false, news: [], text: 'x' },
  })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  await turn($)
  await $.tool.call({ tool: 'mcp__foreman__compact', keep: 'rules of chat-1' } as never)
  it.session = 'chat-2'
  it.drop = null
  await $.prompt.submit({ text: 'hello', wait: false, origin: { kind: 'composer' } })
  await (await turn($))()
  await clock.advance(5 * TICK_MS)
  expect(it.prompts).toEqual(['hello'])
  expect(it.compacted).toEqual([])
})

test('a compaction that is refused or skipped is told, and not tried again', async ($, on) => {
  const it = world({ compact: () => ({ skip: 'another plugin said no' }) })
  const clock = stand(on, it)
  await start($)
  const end = await turn($)
  await $.tool.call({ tool: 'mcp__foreman__compact', keep: 'my rules' } as never)
  await end()
  await clock.advance(10 * TICK_MS)
  expect(it.compacted.length).toBe(1)
  expect(it.prompts).toEqual(['You were not compacted: another plugin said no. Your context is as it was.'])
})

test('no compaction follows when the program names what is half done', async ($, on) => {
  const it = world({
    answer: what => {
      if (what === 'compacting') throw new Error('these agents handed in')
      return { orchestrates: true, news: [] }
    },
  })
  const clock = stand(on, it)
  await start($)
  const end = await turn($)
  const answer = await $.tool.call({ tool: 'mcp__foreman__compact', keep: 'my rules' } as never)
  expect(answer.deny).toContain('these agents handed in')
  await end()
  await clock.advance(1000)
  expect(it.compacted).toEqual([])
})

test('the page follows every other compaction at once, but none ahead of time or of an agent', async ($, on) => {
  const it = world()
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  const texts = async (part: Record<string, unknown>) => ((await $.session.compact({ messages: [SUMMARY], ...part } as never)).messages ?? []).map(({ text }) => text).slice(1)
  expect(await texts({ trigger: 'auto' })).toEqual(['THE PAGE'])
  expect(await texts({ trigger: 'manual' })).toEqual(['THE PAGE'])
  expect(await texts({ trigger: 'precompute' })).toEqual([])
  expect(await texts({ trigger: 'auto', agentId: 'a1' })).toEqual([])
  expect(told(it).at(-1)).toEqual({ what: 'compacted', id: 'a1' })
  it.compact = () => ({ skip: 'no' })
  expect(await texts({ trigger: 'auto' })).toEqual([])
})

test('the person takes over work, and the session goes on with it', async ($, on) => {
  const it = world({
    answer: (what, given) => {
      if (what !== 'take') return { orchestrates: what !== 'tick', news: [] }
      return given['which'] === '1 yes' ? { text: 'It is yours.', prompt: 'You coordinate now' } : { text: 'Sessions: 1.' }
    },
  })
  const clock = stand(on, it)
  await start($)
  expect(await typed($, 'foreman', 'take')).toEqual({ text: 'Sessions: 1.' })
  expect(it.prompts).toEqual([])
  expect(await typed($, 'foreman', 'take  1 yes ')).toEqual({ text: 'It is yours.' })
  await clock.advance(TICK_MS)
  expect(it.prompts).toEqual(['You coordinate now'])
  expect(((await typed($, 'foreman')) as { text: string }).text).toContain('/foreman take')
})

test('the person turns the ledger or the reviews off and on', async ($, on) => {
  const it = world({ answer: (what, given) => (what === 'switch' ? { text: `${String(given['tool'])} ${String(given['is_on'])}` } : { orchestrates: false, news: [] }) })
  stand(on, it)
  await start($)
  expect(await typed($, 'foreman', 'ledger off')).toEqual({ text: 'ledger false' })
  expect(await typed($, 'foreman', ' reviews  on')).toEqual({ text: 'reviews true' })
  expect(await typed($, 'foreman', 'notifications off')).toEqual({ text: 'notifications false' })
  // Without saying which way, nothing is turned.
  const asked = it.asks.length
  expect(((await typed($, 'foreman', 'reviews')) as { text: string }).text).toContain('/foreman reviews off')
  expect(it.asks.length).toBe(asked)
})

test('a computer without a build says so', async ($, on) => {
  const it = world({ machine: { sysname: 'Plan9', machine: 'mips' } })
  stand(on, it)
  await start($)
  const answer = await $.tool.call({ tool: 'mcp__foreman__state' } as never)
  expect(answer.deny).toContain('no program for Plan9 mips')
  expect(it.asks).toEqual([])
})

test('the terminal words fit the system', () => {
  expect(terminalWords(false, '0.1.0')).toContain('    ~/.claude/foreman/bin/foreman view')
  expect(terminalWords(true, '0.1.0')).toContain('    & "$env:USERPROFILE\\.claude\\foreman\\bin\\foreman.exe" view')
})

test('the program is told whether the session works, and what still runs when it stops', async ($, on) => {
  const it = world()
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  // Of before the first turn nothing is known.
  expect(it.asks.at(-1)?.given['doing']).toBeUndefined()
  const end = await turn($)
  await clock.advance(TICK_MS)
  expect(it.asks.at(-1)?.given['doing']).toMatchObject({ is_working: true })
  await $.classic.Stop({ stop_hook_active: false, background_tasks: [{ id: 'b1', type: 'shell', status: 'running', description: 'Watch the tests' }] } as never)
  await end()
  await clock.advance(TICK_MS)
  expect(it.asks.at(-1)?.given['doing']).toMatchObject({ is_working: false, runs: [{ id: 'b1', what: 'Watch the tests' }] })
  // One that the person broke off says nothing of what runs, and an agent's turn is not the session's.
  await (await turn($))()
  await turn($, 'a1')
  await clock.advance(TICK_MS)
  expect(it.asks.at(-1)?.given['doing']).toMatchObject({ is_working: false })
  expect((it.asks.at(-1)?.given['doing'] as { runs?: unknown }).runs).toBeUndefined()
})

test('a turn that only waits is told as such, and as work again once something came', async ($, on) => {
  const it = world()
  const clock = stand(on, it)
  let comes = (): void => undefined
  on('tool.call', { tool: 'Yield' }, async () => {
    await new Promise<void>(resolve => {
      comes = resolve
    })
    return { result: { content: '', eventCount: 1, remainingWakeCount: 0 } } as never
  })
  await start($)
  const doing = async () => {
    await clock.advance(TICK_MS)
    return it.asks.at(-1)?.given['doing'] as { is_working: boolean; since: number; waits_since?: number }
  }
  const end = await turn($)
  const before = await doing()
  expect(before.waits_since).toBeUndefined()
  // An agent's wait is not the session's.
  const its = $.tool.call({ tool: 'Yield', agentId: 'a1' } as never)
  expect((await doing()).waits_since).toBeUndefined()
  comes()
  await its
  const waits = $.tool.call({ tool: 'Yield' } as never)
  const waiting = await doing()
  expect(waiting).toMatchObject({ is_working: true, since: before.since })
  expect(waiting.waits_since! > before.since).toBe(true)
  comes()
  await waits
  expect((await doing()).waits_since).toBeUndefined()
  await end()
  expect(await doing()).toMatchObject({ is_working: false })
})

test('a turn that a usage limit ends is told to the program, and one that begins after it', async ($, on) => {
  let orchestrates = false
  const it = world({ answer: what => (what === 'tick' ? { orchestrates, news: [] } : null) })
  const clock = stand(on, it)
  await start($)
  const cuts = () => it.asks.filter(({ what }) => what === 'cut_off').length
  const fails = async (error: string, agent_id?: string) => $.classic.StopFailure({ error, ...(agent_id === undefined ? {} : { agent_id }) } as never)
  await fails('rate_limit')
  expect(cuts()).toBe(0)
  orchestrates = true
  await $.command.run({ command: 'foreman', args: 'on' } as never)
  await clock.advance(TICK_MS)
  const end = await turn($)
  await fails('server_error')
  await fails('rate_limit', 'a1')
  expect(cuts()).toBe(0)
  await fails('rate_limit')
  expect(cuts()).toBe(1)
  await end()
  await clock.advance(TICK_MS)
  const began = () => (it.asks.at(-1)?.given['doing'] as { began: number }).began
  const first = began()
  await (await turn($))()
  await clock.advance(TICK_MS)
  expect(began() > first).toBe(true)
})

test('an agent starts with what the program adds to its task, and without it where there is nothing', async ($, on) => {
  let text: string | null = 'NOTES OF THE LAST'
  const it = world({ answer: what => (what === 'starting' ? { text } : { orchestrates: true, news: [] }) })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  await $.agent.spawn({ prompt: 'You work on W-01', description: 'Write it' } as never)
  // Stopped a moment ago, and that is told before the next one starts.
  it.agents = [{ id: 'a1', tokenCount: 0, taskStatus: 'killed' }]
  text = null
  await $.agent.spawn({ prompt: 'You work on W-01', description: 'Go on' } as never)
  expect(it.spawned).toEqual(['You work on W-01\n\nNOTES OF THE LAST', 'You work on W-01'])
  // What the record says is the task is the one that was given.
  expect(told(it).filter(({ what }) => what === 'began')[0]).toMatchObject({ task: 'You work on W-01' })
  const asked = it.asks.map(({ what, given }) => (what === 'agents' ? (given['told'] as { what: string }[])[0]?.what : what))
  expect(asked.slice(-3)).toEqual(['ended', 'starting', 'began'])
})

test('a review that starts names the quick checks that are lacking', async ($, on) => {
  let text: string | null = 'W-1: none yet'
  const it = world({ answer: what => (what === 'unchecked' ? { text } : { orchestrates: true, news: [] }) })
  on('tool.call', () => ({ result: 'done', context: ['of its own'] }) as never)
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  const review = { tool: 'mcp__adversarial-review__review_run', action: 'start', cwd: '/w/side' }
  expect((await $.tool.call(review as never)).context).toEqual(['of its own', 'W-1: none yet'])
  text = null
  expect((await $.tool.call(review as never)).context).toEqual(['of its own'])
  // Nothing is asked for what else is done with one.
  await $.tool.call({ ...review, action: 'finish' } as never)
  const asked = it.asks.filter(({ what }) => what === 'unchecked')
  expect(asked.map(({ given }) => given['at'])).toEqual(['/w/side', '/w/side'])
})

test('an agent starts though the program fails', async ($, on) => {
  const it = world({
    answer: what => {
      if (what === 'starting') throw new Error('no')
      return { orchestrates: true, news: [] }
    },
  })
  const clock = stand(on, it)
  await start($)
  await clock.advance(TICK_MS)
  await $.agent.spawn({ prompt: 'You work on W-01', description: 'Write it' } as never)
  expect(it.spawned).toEqual(['You work on W-01'])
})

describe('a chat whose foreman is too old for the record', () => {
  /** A session that coordinates work until `it.isOld` is set. */
  const aging = (part: Partial<World> = {}) => {
    const it = { isOld: false, ...world(part) }
    const { answer } = it
    it.answer = (what, given) => (it.isOld && what !== 'install' && what !== 'switch' ? tooOld() : answer(what, given))
    return it
  }

  test('is told once what to type, whatever is asked and however often', async ($, on) => {
    const it = aging()
    const clock = stand(on, it)
    await start($)
    await clock.advance(TICK_MS)
    expect(it.toasts).toEqual([])
    it.isOld = true
    // Several questions are under way at once.
    await Promise.all([report($, 'completed', 'REPORT'), $.agent.spawn({ prompt: 'x', description: 'x' } as never), $.tool.call({ tool: 'mcp__foreman__state' } as never), clock.advance(TICK_MS)])
    await clock.advance(30 * TICK_MS)
    expect(it.toasts.length).toBe(1)
    expect(it.toasts[0]).toContain('until you type /reload-plugins')
    expect(it.toasts[0]).toContain('update the plugin foreman first')
    // Whoever comes back to the chat later finds it there.
    expect(it.lines).toEqual(it.toasts)
    // It may be used for a while, as where the newer one was taken back.
    it.isOld = false
    await clock.advance(13 * TICK_MS)
    it.isOld = true
    await clock.advance(13 * TICK_MS)
    it.session = 'chat-2'
    await clock.advance(13 * TICK_MS)
    await $.tool.call({ tool: 'mcp__foreman__piece', action: 'start' } as never)
    expect(it.toasts.length).toBe(1)
    expect(it.lines.length).toBe(1)
  })

  test('is told though only something else than a look is refused', async ($, on) => {
    const it = world({ answer: what => (what === 'agents' ? tooOld() : { orchestrates: true, news: [] }) })
    const clock = stand(on, it)
    await start($)
    await clock.advance(TICK_MS)
    await report($, 'completed', 'REPORT')
    expect(it.toasts.length).toBe(1)
  })

  test('is told nothing of any other failure, and asks as often as ever', async ($, on) => {
    let isBroken = false
    const it = world({
      answer: () => {
        if (isBroken) throw new Error("foreman's record could not be used: schema 99, /reload-plugins")
        return { orchestrates: true, news: [] }
      },
    })
    const clock = stand(on, it)
    await start($)
    await clock.advance(TICK_MS)
    isBroken = true
    const before = it.asks.length
    await clock.advance(12 * TICK_MS)
    expect(it.asks.length - before).toBeGreaterThan(10)
    expect((await $.tool.call({ tool: 'mcp__foreman__state' } as never)).deny).toContain('could not be used')
    expect([...it.toasts, ...it.lines]).toEqual([])
  })

  test('hears nothing while it coordinates nothing, until Claude would begin to', async ($, on) => {
    const it = aging({ answer: () => ({ orchestrates: false, news: [] }), usd: 0 })
    const clock = stand(on, it)
    await start($)
    await clock.advance(13 * TICK_MS)
    it.isOld = true
    await (await turn($))()
    it.usd = 1
    await (await turn($))()
    await $.agent.spawn({ prompt: 'x', description: 'x' } as never)
    await $.tool.call({ tool: 'mcp__foreman__state' } as never)
    await $.tool.call({ tool: 'mcp__foreman__compact', keep: 'x' } as never)
    await $.tool.call({ tool: 'mcp__foreman__piece', action: 'start', agentId: 'a1' } as never)
    await clock.advance(13 * TICK_MS)
    // It was loaded in order, and is another session now.
    it.session = 'chat-2'
    await clock.advance(13 * TICK_MS)
    expect(it.asks.some(({ what }) => what === 'cost')).toBe(true)
    expect([...it.toasts, ...it.lines]).toEqual([])
    await $.tool.call({ tool: 'mcp__foreman__piece', action: 'start' } as never)
    expect(it.toasts.length).toBe(1)
    expect(it.lines).toEqual(it.toasts)
    expect(it.lines[0]).toContain('until you type /reload-plugins')
  })

  test('is looked at once a minute, until a look goes through', async ($, on) => {
    const it = aging()
    const clock = stand(on, it)
    const looks = async (count: number) => {
      const before = it.asks.filter(({ what }) => what === 'tick').length
      await clock.advance(count * TICK_MS)
      return it.asks.filter(({ what }) => what === 'tick').length - before
    }
    await start($)
    await clock.advance(TICK_MS)
    expect(await looks(12)).toBe(12)
    it.isOld = true
    await looks(1)
    expect(await looks(24)).toBe(2)
    // What never opens the record goes through, and says nothing of it.
    let meanwhile = 0
    for (let at = 0; at < 12; at += 1) {
      await typed($, 'foreman', 'ledger off')
      meanwhile += await looks(1)
    }
    expect(meanwhile).toBe(1)
    it.isOld = false
    await looks(12)
    expect(await looks(12)).toBe(12)
  })

  test('has Claude told that only the person can mend it, by a tool and after a compaction', async ($, on) => {
    const it = aging()
    const clock = stand(on, it)
    await start($)
    await clock.advance(TICK_MS)
    it.isOld = true
    for (const tool of ['state', 'piece', 'compact']) {
      const { deny } = await $.tool.call({ tool: `mcp__foreman__${tool}`, keep: 'x' } as never)
      expect(deny).toContain('Only the person can')
      expect(deny).toContain('/reload-plugins')
      expect(deny).toContain('do not call its tools')
      expect(deny).toContain('update the plugin foreman first')
    }
    const page = (await $.session.compact({ messages: [SUMMARY], trigger: 'auto' } as never)).messages?.at(-1)?.text
    expect(page).toContain('Only the person can')
    expect(page).not.toContain("Call foreman's tool")
  })

  for (const typing of ['on', 'take']) {
    test(`answers /foreman ${typing} in words, which is telling the person`, async ($, on) => {
      const it = aging({ answer: () => ({ orchestrates: false, news: [] }) })
      const clock = stand(on, it)
      await start($)
      await clock.advance(TICK_MS)
      it.isOld = true
      const { text } = (await typed($, 'foreman', typing)) as { text: string }
      expect(text).toContain('until you type /reload-plugins')
      await $.tool.call({ tool: 'mcp__foreman__piece', action: 'start' } as never)
      await clock.advance(13 * TICK_MS)
      expect([...it.toasts, ...it.lines]).toEqual([])
    })
  }

  test('says it at its very first look too, whether or not it coordinates', async ($, on) => {
    const it = world({ answer: tooOld })
    const clock = stand(on, it)
    await start($)
    await clock.advance(1)
    expect(it.toasts.length).toBe(1)
    expect(it.toasts[0]).toContain('until you type /reload-plugins')
    expect(it.toasts[0]).toContain('update the plugin foreman first')
    expect(it.lines).toEqual(it.toasts)
    const { deny } = await $.tool.call({ tool: 'mcp__foreman__piece', action: 'start' } as never)
    expect(deny).toContain('Only the person can')
    expect(deny).toContain('update the plugin foreman first')
    expect(deny).toContain('do not call its tools')
    expect(((await typed($, 'foreman', 'on')) as { text: string }).text).toContain(it.toasts[0])
    it.session = 'chat-2'
    await clock.advance(30 * TICK_MS)
    expect(it.toasts.length).toBe(1)
    expect(it.lines.length).toBe(1)
  })

  test('is as any other once a look goes through, though its first ones were refused', async ($, on) => {
    const it = aging({
      agents: [{ id: 'a1', tokenCount: 9, taskStatus: 'running', status: 'running' }],
      answer: (what, given) => (what === 'tick' ? { orchestrates: true, news: [], workers: given['is_start'] === true ? [67] : null } : { orchestrates: true }),
    })
    const clock = stand(on, it)
    const looks = () => it.asks.filter(({ what }) => what === 'tick')
    it.isOld = true
    await start($)
    await clock.advance(24 * TICK_MS)
    expect(looks().length).toBe(3)
    it.isOld = false
    await clock.advance(12 * TICK_MS)
    // Only the look of a start has what is at work and the workers.
    expect(looks()[3]?.given).toMatchObject({ is_start: true, agents: ['a1'] })
    expect(it.workers.length).toBe(1)
    expect(told(it)).toMatchObject([{ what: 'began', id: 'a1' }])
    const before = looks().length
    await clock.advance(12 * TICK_MS)
    expect(looks().length - before).toBe(12)
    expect(looks().at(-1)?.given['is_start']).toBe(false)
  })

  test('that coordinates nothing looks no more once a look goes through', async ($, on) => {
    const it = aging({ answer: () => ({ orchestrates: false, news: [] }) })
    const clock = stand(on, it)
    it.isOld = true
    await start($)
    await clock.advance(12 * TICK_MS)
    expect(it.asks.length).toBe(2)
    it.isOld = false
    await clock.advance(36 * TICK_MS)
    expect(it.asks.length).toBe(3)
  })
})

describe('a chat whose first look fails', () => {
  /** The program is busy until `it.isFree` is set; then the looks say whether the chat coordinates. */
  const busy = (orchestrates: boolean) => {
    const it = { isFree: false, ...world() }
    it.answer = what => {
      if (what !== 'tick') return { orchestrates, text: '' }
      if (!it.isFree) throw new Error('busy')
      return { orchestrates, news: [] }
    }
    return it
  }
  const looks = (it: World) => it.asks.filter(({ what }) => what === 'tick')

  test('is looked at again until a look goes through', async ($, on) => {
    const it = busy(true)
    const clock = stand(on, it)
    await start($)
    await clock.advance(13 * TICK_MS)
    const failed = looks(it).length
    expect(failed).toBeGreaterThan(1)
    expect(looks(it).map(({ given }) => given['is_start'])).toEqual(Array(failed).fill(true))
    it.isFree = true
    await clock.advance(13 * TICK_MS)
    expect(looks(it)[failed]?.given['is_start']).toBe(true)
    const before = looks(it).length
    await clock.advance(12 * TICK_MS)
    expect(looks(it).length - before).toBe(12)
    expect(looks(it).at(-1)?.given['is_start']).toBe(false)
    await report($, 'completed', 'REPORT')
    expect(told(it)).toContainEqual(expect.objectContaining({ what: 'ended', id: 'a1' }))
    expect([...it.toasts, ...it.lines]).toEqual([])
  })

  test('looks no more once one went through, where it coordinates nothing', async ($, on) => {
    const it = busy(false)
    const clock = stand(on, it)
    await start($)
    await clock.advance(12 * TICK_MS)
    expect(looks(it).length).toBe(2)
    it.isFree = true
    await clock.advance(36 * TICK_MS)
    expect(looks(it).length).toBe(3)
    expect([...it.toasts, ...it.lines]).toEqual([])
  })

  test('is not settled by the look of the session before, which was under way when it began', async ($, on) => {
    let letGo: (value: unknown) => void = () => {}
    const nothing = { orchestrates: false, news: [] }
    const it = world({
      answer: (what, given) => (what === 'tick' && given['session'] === 'chat-1' ? new Promise(resolve => (letGo = resolve)) : nothing),
    })
    const clock = stand(on, it)
    await start($)
    await clock.advance(TICK_MS)
    it.session = 'chat-2'
    await clock.advance(TICK_MS)
    letGo(nothing)
    await clock.advance(13 * TICK_MS)
    expect(looks(it).map(({ given }) => [given['session'], given['is_start']])).toEqual([['chat-1', true], ['chat-2', true]])
  })

  test('is not settled by an ordinary look, which was under way when the chat was left and resumed', async ($, on) => {
    let letGo: (value: unknown) => void = () => {}
    const fine = { orchestrates: true, news: [] }
    let isSlow = false
    const it = world({ answer: what => (what === 'tick' && isSlow ? new Promise(resolve => (letGo = resolve)) : fine) })
    const clock = stand(on, it)
    await start($)
    await clock.advance(TICK_MS)
    isSlow = true
    await clock.advance(TICK_MS)
    isSlow = false
    const before = looks(it)
    expect(before.at(-1)?.given['is_start']).toBe(false)
    for (const session of ['chat-2', 'chat-1']) {
      it.session = session
      await clock.advance(TICK_MS)
    }
    letGo(fine)
    await clock.advance(13 * TICK_MS)
    expect(looks(it).slice(before.length).map(({ given }) => given['is_start'])[0]).toBe(true)
  })

  test('asks no more as at a start once it was answered, though a later step of that look fails', async ($, on) => {
    const it = world({
      answer: what => {
        if (what === 'landed') throw new Error('git is gone')
        return { orchestrates: true, has_plan: true, news: [] }
      },
    })
    const clock = stand(on, it)
    await start($)
    await clock.advance(6 * TICK_MS)
    const [first, ...later] = looks(it).map(({ given }) => given['is_start'])
    expect(first).toBe(true)
    expect(later.length).toBeGreaterThan(4)
    expect(later).toEqual(Array(later.length).fill(false))
  })
})

describe('a look that is owed after a command', () => {
  /**
   * A chat that coordinates nothing until a command says it does. `first` is how
   * its first look ends, and `after` every look from then on.
   */
  const owing = (first: () => unknown = () => ({ orchestrates: false, news: [] })) => {
    let count = 0
    const it = world()
    it.answer = what => {
      if (what === 'take') return { text: 'It is yours.', prompt: 'You coordinate now' }
      if (what !== 'tick') return { orchestrates: true, text: 'done' }
      count += 1
      return count === 1 ? first() : { orchestrates: true, news: [] }
    }
    return it
  }
  const looks = (it: World) => it.asks.filter(({ what }) => what === 'tick').length
  /** Looks twice as often as the slow pace at most, and then at the usual one. */
  const goOn = async (it: World, clock: ReturnType<typeof stand>) => {
    await clock.advance(2 * TICK_MS)
    expect(looks(it)).toBeGreaterThan(1)
    const before = looks(it)
    await clock.advance(12 * TICK_MS)
    expect(looks(it) - before).toBe(12)
  }

  for (const [typing, args] of [['on', 'on'], ['take', 'take 1 yes']]) {
    test(`is made once the one under way is over, after /foreman ${typing}`, async ($, on) => {
      let letGo: (value: unknown) => void = () => {}
      const it = owing(() => new Promise(resolve => (letGo = resolve)))
      const clock = stand(on, it)
      await start($)
      await clock.advance(1)
      await typed($, 'foreman', args)
      expect(looks(it)).toBe(1)
      letGo({ orchestrates: false, news: [] })
      await goOn(it, clock)
    })
  }

  test('is made again where it failed', async ($, on) => {
    let isBusy = false
    const it = owing()
    const { answer } = it
    it.answer = (what, given) => {
      if (what === 'tick' && isBusy) {
        isBusy = false
        throw new Error('busy')
      }
      return answer(what, given)
    }
    const clock = stand(on, it)
    await start($)
    await clock.advance(1)
    isBusy = true
    await typed($, 'foreman', 'on')
    expect(looks(it)).toBe(2)
    await clock.advance(2 * TICK_MS)
    expect(looks(it)).toBeGreaterThan(2)
    const before = looks(it)
    await clock.advance(12 * TICK_MS)
    expect(looks(it) - before).toBe(12)
  })

  test('is owed no more once it was answered', async ($, on) => {
    let isOn = true
    const it = owing()
    const { answer } = it
    it.answer = (what, given) => (what === 'tick' && !isOn ? { orchestrates: false, news: [] } : answer(what, given))
    const clock = stand(on, it)
    await start($)
    await clock.advance(1)
    await typed($, 'foreman', 'on')
    isOn = false
    await typed($, 'foreman', 'off')
    const before = looks(it)
    await clock.advance(30 * TICK_MS)
    expect(looks(it)).toBe(before)
  })
})

describe('news of the plan', () => {
  /**
   * A session with a plan. `words` is what the program would say of it at this
   * moment, until it hears that the session has just that; `news` what it
   * gives once.
   */
  const planned = () => {
    const now = { words: null as string | null, news: null as string | null, ticks: [] as string[], isSeen: true, told: [] as unknown[], isBusy: false }
    const it = world()
    it.answer = (what, given) => {
      if (what === 'tick') return { orchestrates: given['session'] === 'chat-1', has_plan: given['session'] === 'chat-1', news: now.ticks.splice(0) }
      if (what === 'told') {
        if (now.isBusy) throw new Error('the record is busy')
        now.told.push(given['plan'])
        if ((given['plan'] as string[]).includes(`to tell ${now.words}`)) now.words = null
        return null
      }
      if (what !== 'landed') return { orchestrates: true, text: 'done' }
      if (given['gives'] === false) return { waits: now.words !== null || now.news !== null, failed: null }
      const { news, words } = now
      now.news = null
      const isTold = now.isSeen && words !== null
      return { news, plan: isTold ? { text: words, told: [`to tell ${words}`] } : null, waits: words !== null && !isTold, failed: null }
    }
    return { it, now }
  }
  /** How often the words were asked for. */
  const given = (it: World) => it.asks.filter(({ what, given }) => what === 'landed' && given['gives'] === true).length
  const looked = (it: World) => it.asks.filter(({ what, given }) => what === 'landed' && given['gives'] === false).length

  test('is not told of a row that the session settled in the turn of the landing', async ($, on) => {
    const { it, now } = planned()
    const clock = stand(on, it)
    await start($)
    await clock.advance(1)
    const end = await turn($)
    now.words = 'X4: all of it landed: done?'
    await clock.advance(TICK_MS)
    // The rows are brought up to date during the turn all the same.
    expect(looked(it)).toBeGreaterThan(1)
    expect(given(it)).toBe(0)
    now.words = null
    await end()
    await clock.advance(3 * TICK_MS)
    expect(it.prompts).toEqual([])
  })

  test('is told after the turn in the words of that moment, and once', async ($, on) => {
    const { it, now } = planned()
    const clock = stand(on, it)
    await start($)
    const end = await turn($)
    now.words = '2 tickets open'
    await clock.advance(TICK_MS)
    await $.prompt.submit({ text: 'hello', wait: false, origin: { kind: 'composer' } })
    now.words = '1 ticket open'
    await end()
    // Before the next look: the end of the turn sees to it.
    await clock.advance(1000)
    expect(it.prompts).toEqual(['hello', '1 ticket open'])
    await clock.advance(5 * TICK_MS)
    expect(it.prompts.length).toBe(2)
    expect(now.told).toEqual([['to tell 1 ticket open']])
  })

  test('is asked for anew where the prompt with it does not go in', async ($, on) => {
    const { it, now } = planned()
    const clock = stand(on, it)
    it.drop = 'a Stop stands'
    now.words = '2 tickets open'
    await start($)
    await clock.advance(2 * TICK_MS)
    expect(given(it)).toBeGreaterThan(0)
    expect(now.told).toEqual([])
    now.words = '1 ticket open'
    it.drop = null
    await clock.advance(60_000 + TICK_MS)
    expect(it.prompts).toEqual(['1 ticket open'])
  })

  for (const [why, stops] of [
    ['are refused', (it: World, is: boolean) => (it.drop = is ? 'a Stop stands' : null)],
    ['fail', (it: World, is: boolean) => (it.isPromptLost = is)],
  ] as const) {
    test(`is asked for once a minute while prompts ${why}, and again at the end of a turn`, async ($, on) => {
      const { it, now } = planned()
      const clock = stand(on, it)
      stops(it, true)
      now.words = '2 tickets open'
      await start($)
      await clock.advance(30_000)
      expect(given(it)).toBe(1)
      await clock.advance(35_000)
      expect(given(it)).toBe(2)
      // Other news is not held back with it.
      stops(it, false)
      now.ticks = ['An agent is silent.']
      await clock.advance(TICK_MS)
      expect(it.prompts).toEqual(['An agent is silent.'])
      const end = await turn($)
      now.words = '1 ticket open'
      await end()
      // Before the next look.
      await clock.advance(1000)
      expect(it.prompts).toEqual(['An agent is silent.', '1 ticket open'])
      expect(now.told).toEqual([['to tell 1 ticket open']])
    })
  }

  /** A session whose program is being asked for the words, and what lets it answer. */
  const wording = async ($: Engine, on: On) => {
    const { it, now } = planned()
    const clock = stand(on, it)
    const { answer } = it
    let letGo: () => void = () => {}
    it.answer = async (what, given) => {
      const said = answer(what, given)
      if (given['gives'] === true) await new Promise<void>(resolve => (letGo = resolve))
      return said
    }
    Object.assign(now, { words: 'A: done?', news: 'a question of the person' })
    await start($)
    await clock.advance(1)
    expect(given(it)).toBe(1)
    it.answer = answer
    await $.prompt.submit({ text: 'Mark A done', wait: false, origin: { kind: 'composer' } })
    letGo()
    await clock.advance(1)
    expect(it.prompts).toEqual(['Mark A done'])
    expect(now.told).toEqual([])
    return { it, now, clock }
  }

  test('lets a prompt go first that went in while it was worded, before its turn began', async ($, on) => {
    const { it, now, clock } = await wording($, on)
    const end = await turn($)
    now.words = 'B is ready'
    await end()
    await clock.advance(1000)
    expect(it.prompts).toEqual(['Mark A done', 'a question of the person\n\nB is ready'])
  })

  test('waits for one look only where that prompt starts no turn', async ($, on) => {
    const { it, clock } = await wording($, on)
    await clock.advance(TICK_MS)
    expect(it.prompts).toEqual(['Mark A done', 'a question of the person\n\nA: done?'])
  })

  test('waits for the end of a turn that began while it was worded, and what is given once is kept', async ($, on) => {
    const { it, now } = planned()
    const clock = stand(on, it)
    const { answer } = it
    let letGo: () => void = () => {}
    it.answer = async (what, given) => {
      const said = answer(what, given)
      if (given['gives'] === true && it.prompts.length === 0 && now.news === null) await new Promise<void>(resolve => (letGo = resolve))
      return said
    }
    Object.assign(now, { words: '2 tickets open', news: 'a question of the person' })
    await start($)
    await clock.advance(TICK_MS)
    expect(given(it)).toBe(1)
    const end = await turn($)
    letGo()
    await clock.advance(TICK_MS)
    expect(it.prompts).toEqual([])
    it.answer = answer
    now.words = '1 ticket open'
    await end()
    await clock.advance(1000)
    expect(it.prompts).toEqual(['a question of the person\n\n1 ticket open'])
  })

  test('goes in with the other news, in one prompt however long its words take', async ($, on) => {
    const { it, now } = planned()
    const clock = stand(on, it)
    const { answer } = it
    let letGo: (() => void)[] = []
    it.answer = async (what, given) => {
      const said = answer(what, given)
      if (given['gives'] === true) await new Promise<void>(resolve => letGo.push(resolve))
      return said
    }
    await start($)
    const end = await turn($)
    Object.assign(now, { words: '1 ticket open', ticks: ['An agent is silent.'] })
    await clock.advance(TICK_MS)
    await end()
    await clock.advance(3 * TICK_MS)
    expect(it.prompts).toEqual([])
    for (const go of letGo) go()
    await clock.advance(1)
    it.answer = answer
    await clock.advance(3 * TICK_MS)
    expect(it.prompts).toEqual(['An agent is silent.\n\n1 ticket open'])
  })

  test('is not told twice where the program does not hear that it was', async ($, on) => {
    const { it, now } = planned()
    const clock = stand(on, it)
    Object.assign(now, { words: '1 ticket open', isBusy: true })
    await start($)
    await clock.advance(3 * TICK_MS)
    expect(it.prompts).toEqual(['1 ticket open'])
    now.isBusy = false
    await clock.advance(3 * TICK_MS)
    expect(it.prompts.length).toBe(1)
    expect(now.told).toEqual([['to tell 1 ticket open']])
  })

  for (const [why, makes] of [
    ['the tickets are not known', (now: { isSeen: boolean }, is: boolean) => (now.isSeen = is)],
    ['the program fails', (_now: object, _is: boolean) => {}],
  ] as const) {
    test(`is asked for once a minute while ${why}, and other news goes in`, async ($, on) => {
      const { it, now } = planned()
      const clock = stand(on, it)
      const { answer } = it
      if (why === 'the program fails') {
        it.answer = (what, given) => {
          if (given['gives'] === true) throw new Error('git is gone')
          return answer(what, given)
        }
      }
      now.words = '1 ticket open'
      makes(now, false)
      await start($)
      await clock.advance(6 * TICK_MS)
      expect(given(it)).toBe(1)
      now.ticks = ['An agent is silent.']
      await clock.advance(TICK_MS)
      expect(it.prompts).toEqual(['An agent is silent.'])
      it.answer = answer
      makes(now, true)
      await clock.advance(60_000)
      expect(it.prompts).toEqual(['An agent is silent.', '1 ticket open'])
    })
  }

  test('of one session is not told to the next', async ($, on) => {
    const { it, now } = planned()
    const clock = stand(on, it)
    Object.assign(now, { words: 'for chat-1', isBusy: true })
    await start($)
    await clock.advance(TICK_MS)
    expect(it.prompts).toEqual(['for chat-1'])
    await turn($)
    now.isBusy = false
    it.session = 'chat-2'
    await (await turn($))()
    await clock.advance(5 * TICK_MS)
    expect(it.prompts.length).toBe(1)
    expect(now.told).toEqual([])
    expect(it.asks.some(({ what, given }) => what === 'landed' && given['session'] === 'chat-2')).toBe(false)
  })
})
