import type { EngineInterface, Register } from 'claude-code'

import { Meter } from './cost.ts'
import { windowsPath } from './paths.ts'
import { TooOld, buildFor, homeFrom, isWindows, noBuildFor, programOf } from './program.ts'
import type { Ask, Machine } from './program.ts'
import { COPY_FOLDER, terminalWords } from './terminal.ts'
import { TOOLS } from './tools.ts'
import type { ToolName } from './tools.ts'
import { Watch, hasLeft, isEmptyWait, runsOf } from './watch.ts'
import type { Doing, Size, Told } from './watch.ts'
import { PROMPT, USUAL_RESERVE, workerOf } from './workers.ts'

/** How often a session that coordinates work asks what is new. */
const TICK_MS = 5000

/** Every how many of these a session asks that is known and coordinates nothing now, whose program is too old for the record, or whose first look did not go through. */
const SLOWLY = 12

/** How long the program may take: git is asked several times for each piece, and Windows looks a new program over. */
const PROGRAM_TIMEOUT_MS = 60_000
// How often the program is told something of an agent that it does not take.
const MOST_TRIES = 20

/** How often it is asked anew how large a context may get. */
const WINDOW_EVERY_MS = 300_000

/** After a turn, how long until the compaction it asked for. The turn has to be over for Claude Code too. */
const SETTLE_MS = 300

/** How long until the words on the plan are asked for again where they could not be had or did not go in: that asks the tracker, too much for every look. */
const PLAN_AGAIN_MS = 60_000

const HELP =
  '/foreman on: this session coordinates work, before its first piece too. /foreman off: it no longer does. ' +
  '/foreman take: takes over the work of another session of this project. ' +
  '/foreman ledger off, /foreman reviews off: turns that tool off altogether, and on again with on. ' +
  '/foreman notifications off: your phone does not tell you any more that a decision waits, until you say on. /foreman-terminal: the terminal view.'

// The build of the program for this computer, or why there is none.
let programPath: string | null = null
let noProgram = 'foreman has not started'
let onWindows = false
let homeFolder: string | undefined
// Whether this session coordinates work, as the program last said.
let isOn = false
// Whether the record has this session: it coordinated work once, or is to take some over. The person may flag that work,
// or give it other work, long after.
let isKnown = false
let ticks = 0
// Whether a turn of the session's own runs.
let isTurnRunning = false
// What the program is told that the session does; undefined until a turn of it begins or ends.
let doing: Doing | undefined
// When its last turn began: whoever goes on need not be woken.
let began: number | undefined
// What still runs, as Claude Code said last in the turn that ends.
let runs: Doing['runs']
// What the session's next compaction is to keep, once it asked for one.
let toKeep: string | null = null
let isCompacting = false
// The words on the context's size that go with the next prompt.
let size: string | null = null
// What was heard of the last compaction; null for nothing since one was asked for by the command.
let heard: Heard | null = null
// The size of before the last compaction. Claude Code gives it until the next answer comes.
let staleTokens: number | undefined
// What the session is to be told and could not be yet, in words of when it was found. News of the plan is not among it:
// the session may settle that in the turn that it waits for.
let untold: string[] = []
// Whether the program has something to say of landed work and the plan. It keeps it, and words it once it can go in.
let planWaits = false
// What the session was told of the plan, by the program's names for it, until the program has heard that.
let planTold: string[] = []
// Before when the words on the plan are not asked for, as they could not be had a moment ago, or did not go
// in. The end of a turn clears it.
let planNotBefore = 0
// Whether what waits is being told just now: asking for words takes a while, and two at once would be two prompts.
let isDelivering = false
// How many prompts were seen that are not this plugin's: one that goes in while words are asked for goes first. Only its
// turn would show it otherwise, and that begins later, or not at all.
let prompts = 0
// What the program is still to be told of agents, and whether that goes on now.
let toTell: { told: Told[]; tries: number }[] = []
let telling: Promise<void> | undefined
// The messages on jobs that were handed over, by what they are of. The program gives each again until it hears that the
// session has it: the notes in it stand nowhere else.
let over = new Map<string, { ids: number[]; text: string; isTold: boolean }>()
// What agents are still to be told in their own conversations, by agent, and whether that goes in just now.
let reminders = new Map<string, { text: string; isGoing: boolean }>()
// The agents to whose tasks foreman added nothing: one of them would take a reminder for foreign.
let wordless = new Set<string>()
// The agents that were compacted since the look under way, or the last one, began.
let compactedSince = new Set<string>()
let isTicking = false
let watch = new Watch()
let meter = new Meter()
// The workers there are, by size, each with what takes it back.
let workersNow = new Map<number, () => Promise<void>>()
let isMakingWorkers = false
// How many tokens before its limit Claude Code compacts; null where it does not by itself, undefined until asked.
let reserve: number | null | undefined
// The window that this session is compacted by, where it is known: less than the model's, if the person set one.
let ownWindow: { tokens: number; isSet: boolean } | undefined
let windowAskedAt = 0
// The session that all of this is of.
let mine = ''
// Whether the record was too new for this program when it was last asked for, until a look goes through.
let isTooOld = false
// Whether a look has gone through since this was loaded: until then nobody knows whether it coordinates.
let hasLooked = false
// Whether the look of a start is still to be answered: from when it is asked for, whether it fails or waits for
// another to end, until an answer for that session is in. Another session keeps it: its own is owed just the same.
let isStartOwed = false
// Whether a command changed whether this session coordinates, and no look that began after it has been answered: one
// under way then answers from before.
let isLookOwed = false
// Whether the person was told of a record that is too new. Like isTooOld and hasLooked, this is of no session, but
// of the program that was loaded with this.
let isToldTooOld = false

/** What is wrong, without the word `Error` before it. */
const reason = (error: unknown): string => (error instanceof Error ? error.message : String(error))

/** The same for Claude, who cannot do what the person is told to do. */
const reasonForClaude = (error: unknown): string => (error instanceof TooOld ? error.forClaude : reason(error))

const written = (path: string): string => (onWindows ? windowsPath(path) : path)

/**
 * After a /clear or a resume the process goes on as another session, and no
 * event tells of that one's start. Nothing of the last one's is its own then.
 *
 * @returns Whether that is so.
 */
async function isAnother($: EngineInterface): Promise<boolean> {
  const id = await $.session.id()
  if (id === mine) return false
  mine = id
  isOn = false
  isKnown = false
  // The look of the new session's start settles it.
  isLookOwed = false
  isTurnRunning = false
  doing = undefined
  began = undefined
  runs = undefined
  toKeep = null
  size = null
  staleTokens = undefined
  untold = []
  planWaits = false
  planTold = []
  planNotBefore = 0
  toTell = []
  over = new Map()
  reminders = new Map()
  wordless = new Set()
  watch = new Watch()
  meter = new Meter()

  return true
}

/**
 * Tells the person, once for each load, that this chat's foreman is too old for
 * the record. The line stays for whoever comes back to the chat later, or sees
 * it in an app that shows no toast.
 */
function tellTooOld($: EngineInterface, error: TooOld): void {
  if (isToldTooOld) return
  isToldTooOld = true
  $.ui.log(error.message)
  $.ui.toast(error.message)
}

/**
 * Asks the program something, as this session in its project. Every question
 * goes through here, so here it is noticed that the record is too new. A session
 * that coordinates nothing is not told of it, as it misses nothing, unless it was
 * so from the first look on: then nobody knows yet whether it coordinates.
 */
async function ask($: EngineInterface, what: Ask, more: Record<string, unknown>): Promise<unknown> {
  // Where the session started: a shell's `cd` does not move this.
  const [session, folder, { context, rateLimits, cost }] = [await $.session.id(), written(await $.session.root()), await $.session.usage()]
  const billed = meter.read(cost, rateLimits, await $.clock.now())
  if (context.tokens !== staleTokens) staleTokens = undefined
  const given = { session, folder, tokens: staleTokens === undefined ? context.tokens : undefined, window: Math.min(context.window, ownWindow?.tokens ?? context.window), ...(rateLimits.length === 0 ? {} : { limits: rateLimits }), ...(billed === undefined ? {} : { cost: billed }), ...(doing === undefined ? {} : { doing }), ...more }

  try {
    return await programOf(async (words, input) => {
      if (programPath === null) throw new Error(noProgram)

      return $.process.run([programPath, ...words], { cwd: $.plugin.root, stdin: input, timeoutMs: PROGRAM_TIMEOUT_MS })
    })(what, given)
  } catch (error) {
    if (error instanceof TooOld) {
      isTooOld = true
      // Who typed one of these gets the same words as its answer.
      if (what === 'turn' || what === 'take') isToldTooOld = true
      else if (isOn || (what === 'tick' && !hasLooked)) tellTooOld($, error)
    }
    throw error
  }
}

/** Notes for whoever looks into it that something was not done. Nothing here may stop the session. */
function note($: EngineInterface, what: string, error: unknown): void {
  $.ui.log(`foreman: ${what}: ${reason(error)}`, { to: 'debug' })
}

async function findProgram($: EngineInterface): Promise<void> {
  let machine: Machine
  try {
    machine = await $.session.machine()
  } catch (error) {
    noProgram = `Claude Code does not say what it runs on: ${reason(error)}`
    return
  }
  const build = buildFor(machine)
  onWindows = isWindows(machine)
  homeFolder = homeFrom(onWindows, { HOME: await $.env.get('HOME'), USERPROFILE: await $.env.get('USERPROFILE') })
  if (build === null) noProgram = noBuildFor(machine)
  else programPath = `${$.plugin.root}/${build}`
}

/** Puts the program where a terminal and the agents can start it; with `isUpdate` only where the person has it. */
async function installCopy($: EngineInterface, isUpdate: boolean): Promise<string | null> {
  if (homeFolder === undefined) throw new Error('your home folder is not known')
  if (isUpdate && !(await $.fs.exists(`${homeFolder}/.claude/foreman/${COPY_FOLDER}`))) return null
  const copy = await ask($, 'install', { is_update: isUpdate })

  return (copy as { version: string } | null)?.version ?? null
}

/** Asks Claude Code when it compacts this session, now and then: the person may change it, or the model. */
async function learnWindow($: EngineInterface): Promise<void> {
  const now = await $.clock.now()
  if (windowAskedAt !== 0 && now - windowAskedAt < WINDOW_EVERY_MS) return
  windowAskedAt = now
  try {
    const { breakdown } = (await $.session.usage({ breakdown: 'summary' })).context
    if (breakdown === undefined) return
    const { isAutoCompactEnabled, autoCompactThreshold, autocompactSource, rawMaxTokens } = breakdown
    reserve = !isAutoCompactEnabled ? null : autoCompactThreshold === undefined ? USUAL_RESERVE : Math.max(rawMaxTokens - autoCompactThreshold, 0)
    ownWindow = { tokens: rawMaxTokens, isSet: autocompactSource === 'env' || autocompactSource === 'settings' }
  } catch (error) {
    note($, 'asking when Claude Code compacts', error)
  }
}

/** How many tokens before a limit Claude Code compacts; null where it does not by itself. */
async function reserveOf($: EngineInterface): Promise<number | null> {
  await learnWindow($)

  return reserve === undefined ? USUAL_RESERVE : reserve
}

/** Has workers that compact at these sizes, and no others. Claude Code knows a new type from the next turn on, so they are there from the start. */
async function haveWorkers($: EngineInterface, sizes: readonly number[]): Promise<void> {
  if (isMakingWorkers) return
  isMakingWorkers = true
  try {
    for (const [size, takeBack] of [...workersNow]) {
      if (sizes.includes(size)) continue
      workersNow.delete(size)
      await takeBack()
    }
    const wanted = sizes.filter(size => !workersNow.has(size))
    if (wanted.length === 0) return
    const kept = await reserveOf($)
    if (kept === null) return
    for (const size of wanted) workersNow.set(size, (await $.agent.register(workerOf(size, kept))).dispose)
  } catch (error) {
    note($, 'making workers', error)
  } finally {
    isMakingWorkers = false
  }
}

/**
 * Tells the program of agents, in the order it came. What it could not take, as while its record is busy, is told
 * again with whatever comes next: that an agent ended, and its report, come only once.
 */
async function tell($: EngineInterface, told: Told[]): Promise<void> {
  if (!isOn) return
  if (told.length > 0) toTell.push({ told, tries: 0 })
  if (toTell.length === 0) return
  telling ??= tellAll($)
  await telling
}

/** Tells what waits to be told, until the program does not take something. */
async function tellAll($: EngineInterface): Promise<void> {
  const whose = mine
  try {
    for (let batch = toTell[0]; batch !== undefined && whose === mine; batch = toTell[0]) {
      try {
        const { orchestrates } = (await ask($, 'agents', { told: batch.told })) as { orchestrates: boolean }
        if (whose !== mine) return
        isOn = orchestrates
      } catch (error) {
        note($, 'telling of an agent', error)
        batch.tries += 1
        // Something that it never takes is not to hold up all that follows.
        if (batch.tries < MOST_TRIES) return
      }
      if (toTell[0] === batch) toTell.shift()
    }
  } finally {
    telling = undefined
  }
}

/**
 * Asks Claude to name what woke it, in a chat whose app does not show it: Zed's
 * leaves out the prompts of plugins, and Claude seems to begin by itself.
 * Known as in the ledger's plugin, by variables that are not documented.
 */
const WOKEN = 'This app does not show the person this message. Begin your reply with one short sentence on what woke you.'

/** Whether an app runs this chat through the adapter that Zed has, and not Claude Code's own screen. */
async function isAdapterChat($: EngineInterface): Promise<boolean> {
  return (
    (await $.env.get('CLAUDE_CODE_ENTRYPOINT')) === 'sdk-ts' &&
    (await $.env.get('CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS')) === '1' &&
    (await $.env.get('CLAUDE_CODE_CHILD_SESSION')) === undefined
  )
}

/** Has the session told what waits for it, all in one prompt. What does not go in waits for the next look, as does what comes while this goes on. */
async function deliver($: EngineInterface): Promise<void> {
  if (isDelivering || !canTell()) return
  isDelivering = true
  try {
    await deliverNow($)
  } finally {
    isDelivering = false
  }
}

/**
 * Whether something waits that can go in now. In a turn it would come a whole
 * turn late: it goes in when that is over, and all but the news of the plan
 * with the next prompt. While the session is compacted, the page is still to
 * come, and goes first.
 */
const canTell = (): boolean => !isTurnRunning && !isCompacting && (hasNews() || planWaits)

/** What the program has to say of the plan: the words, and its names for what they tell. */
type PlanNews = { text: string; told: string[] }

/**
 * Asks for the news of the plan in the words of this moment. Whatever else the
 * answer brings counts as told, and waits with the other news from then on.
 * Null where there is none, or nobody can say: other news goes in all the same.
 */
async function planNews($: EngineInterface, whose: string): Promise<PlanNews | null> {
  // What the session was told would come once more.
  if (!planWaits || planTold.length > 0 || (await $.clock.now()) < planNotBefore) return null
  let isAskedAgain = true
  try {
    const { news, plan, waits, failed } = (await ask($, 'landed', { gives: true })) as { news: string | null; plan: PlanNews | null; waits: boolean; failed?: string | null }
    // That took a while, in which the process may have gone on as another.
    if (await isAnother($)) void tick($, true)
    if (mine !== whose) return null
    if (typeof news === 'string') untold.push(news)
    if (typeof failed === 'string') note($, 'looking for what landed or began', failed)
    planWaits = waits
    isAskedAgain = waits || typeof failed === 'string'

    return plan
  } catch (error) {
    note($, 'asking what there is to say of the plan', error)

    return null
  } finally {
    const now = await $.clock.now()
    if (isAskedAgain && mine === whose) planNotBefore = now + PLAN_AGAIN_MS
  }
}

/** What deliver does, one at a time. */
async function deliverNow($: EngineInterface): Promise<void> {
  const whose = mine
  if (await isAnother($)) void tick($, true)
  if (mine !== whose || !canTell()) return
  const before = prompts
  const plan = await planNews($, whose)
  const now = await $.clock.now()
  if (mine !== whose) return
  // Where a turn or another prompt came first, or this one does not go in below, the words are not kept: the program has
  // not heard that the session has them, and words them anew.
  const keepsWaiting = (): void => {
    if (plan !== null) planWaits = true
  }
  if (isTurnRunning || isCompacting || prompts !== before) return keepsWaiting()
  if (plan === null && !hasNews()) return
  const [waiting, jobs] = [untold, jobsOver()]
  untold = []
  for (const job of jobs) job.isTold = true
  const again = (): void => {
    if (mine !== whose) return
    untold.unshift(...waiting)
    for (const job of jobs) job.isTold = false
    keepsWaiting()
    // Nobody knows when prompts go in again, and wording asks the tracker.
    if (plan !== null) planNotBefore = now + PLAN_AGAIN_MS
  }
  // All in one: each by itself would be a turn, and the last one late.
  try {
    const news = [...waiting, ...(plan === null ? [] : [plan.text]), ...jobs.map(({ text }) => text)]
    if (await isAdapterChat($)) news.push(WOKEN)
    const sent = await $.prompt.submit({ text: news.join('\n\n') })
    if (sent.drop === undefined) {
      if (plan !== null && mine === whose) planTold = plan.told
      await confirm($)
    } else again()
  } catch (error) {
    again()
    note($, 'telling the session something', error)
  }
}

/** Whether an agent is at work, if only waiting for what it started. */
const isAtWork = ({ status }: { status: string }): boolean => status === 'running' || status === 'waiting' || status === 'pending'

/**
 * Reminds agents in their own conversations, which costs the session no turn.
 * What does not go in, as while an agent waits, is tried at the next look until
 * the agent has ended. An older Claude Code may not do it at all: then there is
 * no reminder, and nothing else is lost.
 */
async function remindAgents($: EngineInterface): Promise<void> {
  const mineNow = reminders
  if (mineNow.size === 0) return
  try {
    const atWorkNow = new Set((await $.agent.list()).filter(isAtWork).map(({ id }) => id))
    for (const [id, reminder] of [...mineNow]) {
      if (!atWorkNow.has(id)) mineNow.delete(id)
      // It may have been compacted, or the session have changed, since this began.
      if (reminder.isGoing || mineNow !== reminders || mineNow.get(id) !== reminder) continue
      reminder.isGoing = true
      try {
        const { deny } = await $.session.append({ message: { type: 'user', content: [{ type: 'text', text: reminder.text }] }, agentId: id })
        if (deny !== undefined) throw new Error(deny)
        if (mineNow.get(id) === reminder) mineNow.delete(id)
      } catch (error) {
        reminder.isGoing = false
        note($, 'reminding an agent of its notes', error)
      }
    }
  } catch (error) {
    note($, 'reminding agents of their notes', error)
  }
}

/** The messages on jobs that the session has not got. */
const jobsOver = () => [...over.values()].filter(({ isTold }) => !isTold)

/** Whether there is anything to tell besides the news of the plan. */
const hasNews = (): boolean => untold.length > 0 || jobsOver().length > 0

/** Has the program know which messages on jobs and which news of the plan the session has. Where that fails, the next look does it. */
async function confirm($: EngineInterface): Promise<void> {
  const told = [...over].filter(([, { isTold }]) => isTold)
  const plan = planTold
  if (told.length === 0 && plan.length === 0) return
  try {
    await ask($, 'told', { ids: told.flatMap(([, { ids }]) => ids), plan })
    for (const [key] of told) over.delete(key)
    if (planTold === plan) planTold = []
  } catch (error) {
    note($, 'saying what the session was told', error)
  }
}

/** Has the program know the agents that were at work before anybody followed them: before the first piece, or a reload. */
async function followThose($: EngineInterface): Promise<void> {
  const told: Told[] = []
  for (const agent of await $.agent.list()) {
    if (watch.knows(agent.id) || !(agent.status === 'running' || agent.status === 'waiting')) continue
    const kept = await reserveOf($)
    const isOver = hasLeft(agent)
    if (isOver) watch.hadLeft(agent.id, await $.clock.now())
    else watch.began(agent.id, await $.clock.now())
    told.push({ what: 'began', id: agent.id, title: agent.description, task: '', folder: written(agent.cwd), kind: agent.type, is_there: true, ...(isOver ? { has_left: true } : {}), ...limits(kept) })
    if (agent.model !== undefined) Object.assign(told.at(-1) as object, { model: agent.model })
    if (agent.status === 'waiting') told.push({ what: 'waits', id: agent.id })
  }
  await tell($, told)
}

/** What limits an agent's context besides its type. */
const limits = (kept: number | null): { reserve?: number; window?: number } => ({
  ...(kept === null ? {} : { reserve: kept }),
  ...(ownWindow?.isSet === true ? { window: ownWindow.tokens } : {}),
})

/** The agents that are at work: after a reload of the plugin all go on, and none after Claude Code was started. */
const atWork = async ($: EngineInterface): Promise<string[]> =>
  (await $.agent.list()).filter(isAtWork).map(({ id }) => id)

/** Asks what is new, for a session that coordinates work. */
async function tick($: EngineInterface, isNew = false): Promise<void> {
  // Owed until it is answered: nobody else asks for the start of a new session.
  if (isNew) isStartOwed = true
  if (isTicking) return
  isTicking = true
  const isStart = isStartOwed
  const isSettling = isLookOwed
  compactedSince = new Set()
  const whose = mine
  try {
    await learnWindow($)
    await confirm($)
    // For the page that comes with work which the person gave this session in the view.
    let sizes: Size[] | undefined
    if (isOn) {
      await followThose($)
      const listed = await $.agent.list()
      await tell($, [...watch.look(listed, await $.clock.now()), ...(meter.isBilled ? watch.costs(listed) : [])])
      sizes = watch.sizes(listed)
    }
    const { orchestrates, is_known, news, over: jobs, remind, has_plan, size: words, workers, toast } = (await ask($, 'tick', { is_start: isStart, sizes, ...(isStart ? { agents: await atWork($) } : {}) })) as { orchestrates: boolean; is_known?: boolean; news: string[]; over?: { ids: number[]; text: string }[]; remind?: { id: string; text: string }[]; has_plan?: boolean; size?: string | null; workers?: number[] | null; toast?: string | null }
    isTooOld = false
    hasLooked = true
    if (typeof toast === 'string') $.ui.toast(toast)
    if (whose !== mine) return
    // Not before, and only by one that went out as that of a start: the look of an earlier session settles nothing for
    // this one, nor does one that began before the start was owed.
    if (isStart) isStartOwed = false
    if (isSettling) isLookOwed = false
    isOn = orchestrates
    isKnown = is_known === true
    if (Array.isArray(workers)) void haveWorkers($, workers)
    if (typeof words === 'string') size = words
    untold.push(...news)
    for (const job of jobs ?? []) {
      const key = job.ids.join()
      if (!over.has(key)) over.set(key, { ...job, isTold: false })
    }
    for (const { id, text } of remind ?? []) {
      // What this look found may be of before a compaction. The agent is reminded again once it fills up anew.
      if (!wordless.has(id) && !compactedSince.has(id)) reminders.set(id, { text, isGoing: false })
    }
    // Not waited for: nothing says how long it takes.
    void remindAgents($)
    // At once: until then the page would not have them.
    if (isStart && isOn) await followThose($)
    if (has_plan === true) await askPlan($, whose)
  } catch (error) {
    note($, 'looking for what is new', error)
  } finally {
    isTicking = false
  }
  // Not waited for: a prompt goes in when a running turn ends.
  if (hasNews() || planWaits) void deliver($)
}

/** Has the cost of a session counted that coordinates nothing: the person's budget is for all they do. */
async function count($: EngineInterface): Promise<void> {
  try {
    const { cost, rateLimits } = await $.session.usage()
    if (programPath === null || meter.read(cost, rateLimits, await $.clock.now()) === undefined) return
    const said = (await ask($, 'cost', {})) as { toast?: string | null } | null
    if (typeof said?.toast === 'string') $.ui.toast(said.toast)
  } catch (error) {
    note($, 'counting what the session cost', error)
  }
}

/**
 * Has the program bring the plan up to date with what landed, and say whether the session is to hear of it: not what, since
 * a turn may run for long, and it may be settled by then. By itself: it may take long, and nothing else is to be lost
 * with it.
 */
async function askPlan($: EngineInterface, whose: string): Promise<void> {
  if (untold.length > 0) void deliver($)
  const { waits, failed } = (await ask($, 'landed', { gives: false })) as { waits: boolean; failed?: string | null }
  if (whose === mine) planWaits = waits
  if (typeof failed === 'string') note($, 'looking for what landed or began', failed)
}

/** How full each agent is at this moment, for what the program says of that to the session. Undefined where nobody can say: then it says so, and answers all the same. */
async function sizesNow($: EngineInterface): Promise<Size[] | undefined> {
  if (!isOn) return undefined
  try {
    return watch.sizes(await $.agent.list())
  } catch (error) {
    note($, 'how full the agents are', error)

    return undefined
  }
}

/** Passes a call of one of Claude's tools on. */
async function serve($: EngineInterface, tool: ToolName, call: unknown): Promise<{ result: string } | { deny: string }> {
  const { tool: _tool, tool_use_id: _id, agentId, consent: _consent, requestMeta: _meta, ...input } = call as Record<string, unknown>
  try {
    if (tool === 'compact') {
      if (agentId !== undefined) return { deny: 'only the session itself is compacted by this' }
      // The answer says how full the agent is. No input of Claude's stands for that.
      const sizes = input['agent'] === undefined ? undefined : await sizesNow($)
      const { text, is_for_agent } = (await ask($, 'compacting', { ...input, sizes })) as { text: string; is_for_agent?: boolean }
      if (is_for_agent === true) return { result: text }
      toKeep = String(input['keep'])

      return { result: text }
    }
    const sizes = tool === 'state' ? await sizesNow($) : undefined
    // What foreman's own type is told is kept here alone, for the agents of a chat too.
    const starts = (tool === 'worker' && input['action'] === 'start') || (tool === 'piece' && input['task'] !== undefined)
    const given = starts ? { ...input, prompt: PROMPT } : input
    const { text } = (await ask($, 'tool', { tool, input: given, sizes, ...(agentId === undefined ? {} : { agent: agentId }) })) as { text: string }
    // It may be this session's first piece.
    if (agentId === undefined && tool !== 'state' && !isOn) isOn = true

    return { result: text }
  } catch (error) {
    // A call that would begin to coordinate: this session is not known to do so, and misses foreman all the same.
    if (error instanceof TooOld && agentId === undefined && tool !== 'state' && tool !== 'compact') tellTooOld($, error)

    return { deny: reasonForClaude(error) }
  }
}

/** What an agent that starts is told besides its task: the notes of those before it on its piece. Empty where nothing is, or can be. */
async function addedTo($: EngineInterface, { description, prompt, subagentType, parentAgentId, cwd }: { description: string; prompt: string; subagentType?: string; parentAgentId?: string; cwd?: string }): Promise<string> {
  try {
    // One that was stopped just now is to be known as ended: it may be the one whose work this one goes on with.
    await tell($, watch.look(await $.agent.list(), await $.clock.now()))
    const given = { title: description, task: prompt, ...(subagentType === undefined ? {} : { kind: subagentType }), ...(parentAgentId === undefined ? {} : { parent: parentAgentId }), ...(cwd === undefined ? {} : { folder: written(cwd) }) }

    return ((await ask($, 'starting', given)) as { text?: string | null } | null)?.text ?? ''
  } catch (error) {
    note($, 'what an agent is told that starts', error)

    return ''
  }
}

/** Adds to a call's result what the piece worked on in a folder lacks of its quick checks. Whatever goes wrong here, the result stands. */
async function withUnchecked<T extends { deny?: string; isError?: true; context?: readonly string[] }>($: EngineInterface, done: T, folder: string): Promise<T> {
  if (!isOn || done.deny !== undefined || done.isError === true) return done
  try {
    const text = ((await ask($, 'unchecked', { at: folder })) as { text?: string | null } | null)?.text ?? null

    return text === null ? done : { ...done, context: [...(done.context ?? []), text] }
  } catch (error) {
    note($, 'which quick checks are lacking', error)

    return done
  }
}

/** The size of an agent as Claude Code gives it; undefined where it is not known. */
async function tokensOf($: EngineInterface, id: string): Promise<number | undefined> {
  try {
    return (await $.agent.list()).find(agent => agent.id === id)?.tokenCount
  } catch (error) {
    note($, 'how full an agent is', error)

    return undefined
  }
}

/** What the summary of an agent is to keep; empty where nothing can be said, since it is compacted all the same. */
async function agentKeeps($: EngineInterface, id: string): Promise<string> {
  try {
    return ((await ask($, 'agent_compacting', { id })) as { text: string } | null)?.text ?? ''
  } catch (error) {
    note($, 'what an agent is to keep', error)

    return ''
  }
}

/** The state page for a session that was compacted; empty where it coordinates nothing. */
async function pageAfter($: EngineInterface, trigger: string): Promise<string> {
  try {
    return ((await ask($, 'compacted', { trigger, sizes: await sizesNow($) })) as { text: string } | null)?.text ?? ''
  } catch (error) {
    note($, 'the state page after a compaction', error)

    return error instanceof TooOld ? error.forClaude : "Foreman's state page could not be made after the compaction. Call foreman's tool state."
  }
}

/** What the session's own hook heard of a compaction: why there was none, and whether the state page went in with it. */
type Heard = { skip?: string; hasPage: boolean }

/**
 * Compacts the session with Claude Code's own command, which works where a
 * plugin's call is refused, as in Zed. Its answer does not say what came of
 * it: the session's own hook hears that, and adds the state page. Null where it
 * heard nothing.
 */
async function compactByCommand($: EngineInterface, instructions: string): Promise<Heard | null> {
  heard = null
  try {
    await $.command.run({ command: 'compact', args: instructions })
  } catch (error) {
    note($, 'compacting by the command', error)
  }

  return heard
}

/** Compacts the session as it asked, and has it go on. A turn that began meanwhile is let end first. */
async function compactNow($: EngineInterface): Promise<void> {
  if (toKeep === null || isTurnRunning || isCompacting) return
  const instructions = toKeep
  isCompacting = true
  try {
    const { tokens } = (await $.session.usage()).context
    let skip: string | undefined
    let byCommand: Heard | null = null
    try {
      skip = (await $.session.compact({ instructions })).skip
    } catch (error) {
      // Refused while a turn runs: the end of that one tries again.
      if (isTurnRunning) return
      // The command is a turn of its own, whose end is not to begin another.
      toKeep = null
      byCommand = await compactByCommand($, instructions)
      if (byCommand === null) throw error
      skip = byCommand.skip
    }
    toKeep = null
    if (await isAnother($)) return void tick($, true)
    if (skip !== undefined) {
      untold.push(`You were not compacted: ${skip}. Your context is as it was.`)
    } else if (byCommand !== null) {
      const page = byCommand.hasPage ? " Foreman's state page came with it: go by that." : ''
      untold.unshift(`You asked to be compacted, and it is done.${page} Go on with what you said comes next.`)
    } else {
      staleTokens = tokens
      size = null
      // The plugin's own hook does not hear a compaction that it asked for.
      untold.unshift(`You asked to be compacted, and it is done. ${await pageAfter($, 'plugin')}\n\nGo on with what you said comes next.`)
    }
  } catch (error) {
    toKeep = null
    untold.push(
      `You could not be compacted: ${reason(error)}. Your context is as it was. Ask the person to type this, which keeps what you wanted kept, at a moment that suits them:\n\n/compact ${instructions}`,
    )
  } finally {
    isCompacting = false
  }
  void deliver($)
}

/** The person's `/foreman`. */
async function command($: EngineInterface, args: string): Promise<string> {
  const [what = '', ...rest] = args.trim().split(/\s+/)
  if (what === 'on' || what === 'off') {
    const { text } = (await ask($, 'turn', { is_on: what === 'on' })) as { text: string }
    if (what === 'on') isLookOwed = true
    await tick($)

    return text
  }
  if (what === 'take') {
    const { text, prompt } = (await ask($, 'take', { which: rest.join(' '), sizes: await sizesNow($) })) as { text: string; prompt?: string }
    if (prompt !== undefined) {
      isOn = true
      isLookOwed = true
      untold.push(prompt)
      void deliver($)
    }

    return text
  }

  const [to] = rest
  if ((what === 'ledger' || what === 'reviews' || what === 'notifications') && (to === 'on' || to === 'off')) {
    const { text } = (await ask($, 'switch', { tool: what, is_on: to === 'on' })) as { text: string }

    return text
  }

  return HELP
}

export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    await isAnother($)
    await $.command.register({ name: 'foreman', description: 'Have this session coordinate work (on, off), take over the work of another (take), or turn the ledger, the reviews or the notifications on your phone off or on (ledger off, reviews off, notifications off)' })
    await $.command.register({ name: 'foreman-terminal', description: 'Put the terminal view of all work on this computer and show how to start it' })
    await findProgram($)
    for (const { name, description, inputSchema, isDeferred } of TOOLS) {
      await $.tool.register({ name, description, inputSchema: { ...inputSchema }, isDeferred })
    }
    if (programPath !== null) {
      // Left to run: neither is waited for by the person.
      void installCopy($, true).catch((error: unknown) => note($, "updating the terminal's copy", error))
      // A session that is resumed may have open work.
      void tick($, true)
    }
    $.clock.every(TICK_MS, async () => {
      if (await isAnother($)) return tick($, true)
      const isUsual = (isOn || isLookOwed || hasNews()) && !isTooOld
      if (isUsual || ((isKnown || isTooOld || isStartOwed || isLookOwed) && ++ticks % SLOWLY === 0)) void tick($)
    })

    return next(e)
  })

  on('session.end', async ($, e, next) => {
    // An agent that is at work still has cost what no end of a turn told.
    if (!isOn || e.reason === 'unload') await count($)
    if (isOn && e.reason !== 'unload') {
      try {
        await ask($, 'ended', { session: e.sessionId })
      } catch (error) {
        note($, 'the end of the session', error)
      }
      // After a /clear the process goes on as another session.
      isOn = false
    }

    return next(e)
  })

  on('turn.start', async ($, e, next) => {
    if (await isAnother($)) void tick($, true)
    // An agent in the background starts turns while the session is idle too.
    if (e.agentId === undefined) {
      isTurnRunning = true
      const now = await $.clock.now()
      began = now
      doing = { is_working: true, since: now, began }
      runs = undefined
    }

    return next(e)
  })

  on('turn.complete', async ($, e, next) => {
    const done = await next(e)
    if (e.agentId === undefined) {
      isTurnRunning = false
      // Prompts may go in again, and the tickets may be known.
      planNotBefore = 0
      doing = { is_working: false, since: await $.clock.now(), ...(began === undefined ? {} : { began }), ...(runs === undefined ? {} : { runs }) }
      if (toKeep !== null) $.clock.after(SETTLE_MS, () => void compactNow($))
      else if (hasNews() || planWaits) $.clock.after(SETTLE_MS, () => void deliver($))
    }
    // After an agent's turn too: it may go on when the chat has long answered.
    if (!isOn) void count($)

    return done
  })

  on('prompt.submit', async ($, e, next) => {
    if (e.origin.kind !== 'plugin' || e.origin.name !== 'foreman') prompts += 1
    if (await isAnother($)) void tick($, true)
    if (e.command !== undefined) return next(e)
    const jobs = jobsOver()
    const words = [...untold, ...jobs.map(({ text }) => text), ...(size === null ? [] : [size])]
    if (words.length === 0) return next(e)
    const [whose, waiting, was] = [mine, untold, size]
    untold = []
    size = null
    for (const job of jobs) job.isTold = true
    const done = await next({ ...e, context: [...(e.context ?? []), ...words] })
    if (done.drop === undefined && mine === whose) await confirm($)
    else if (mine === whose) {
      // Nobody else has these any more, such as the person's questions.
      untold.unshift(...waiting)
      size ??= was
      for (const job of jobs) job.isTold = false
    }

    return done
  })

  // Only a session that coordinates work sees the workers, since each costs it a line.
  on('agent.offer', async (_$, e, next) => (e.agent.startsWith('foreman:worker-') && e.agentId === undefined && !isOn ? { isOffered: false } : next(e)))

  on('agent.spawn', async ($, e, next) => {
    // The task of a workflow's agent cannot be added to.
    const more = isOn && e.workflow === undefined ? await addedTo($, e) : ''
    const started = await next(more === '' ? e : { ...e, prompt: `${e.prompt}\n\n${more}` })
    if (isOn && 'agentId' in started && started.agentId !== undefined) {
      const id = started.agentId
      if (more === '') wordless.add(id)
      watch.began(id, await $.clock.now())
      const itself = (await $.agent.list()).find(agent => agent.id === id)
      const folder = itself?.cwd
      const kept = await reserveOf($)
      await tell($, [
        {
          what: 'began',
          id,
          title: e.description,
          task: e.prompt,
          ...(e.model === undefined ? {} : { model: e.model }),
          ...(e.parentAgentId === undefined ? {} : { parent: e.parentAgentId }),
          ...(folder === undefined ? {} : { folder: written(folder) }),
          kind: itself?.type ?? e.subagentType,
          ...limits(kept),
        },
      ])
    }

    return started
  })

  on('agent.report', async ($, e, next) => {
    if (!isOn) return next(e)
    if (isEmptyWait(e.status, e.text)) {
      await tell($, [{ what: 'waits', id: e.agentId }])

      // An agent that waits for its own agent is left as it is.
      return e.parentAgentId === undefined ? { consumed: 'the agent only waits for its own background work' } : next(e)
    }
    // With words of its own it may still wait: they get through, and it goes on.
    const itself = (await $.agent.list()).find(agent => agent.id === e.agentId)
    if (e.status === 'completed' && itself?.status === 'waiting') {
      await tell($, [{ what: 'waits', id: e.agentId }])

      return next(e)
    }
    watch.ended(e.agentId)
    const size = itself === undefined ? [] : [...watch.size(itself), ...(meter.isBilled ? watch.costs([itself]) : [])]
    await tell($, [...size, { what: 'ended', id: e.agentId, how: e.status, has_reported: e.text.trim() !== '', ...(e.text.trim() === '' ? {} : { report: e.text }) }])

    return next(e)
  }).catch((_$, e, next) => next(e)) // Whatever goes wrong here, no report may be lost.

  // Comes before the end of the turn, and not where the person broke it off.
  on('classic.Stop', async (_$, e, next) => {
    runs = e.background_tasks === undefined ? undefined : runsOf(e.background_tasks)

    return next(e)
  })

  // A usage limit ended the turn: foreman wakes the session once that starts anew.
  on('classic.StopFailure', async ($, e, next) => {
    if (isOn && e.agent_id === undefined && e.error === 'rate_limit') {
      try {
        await ask($, 'cut_off', {})
      } catch (error) {
        note($, 'that a limit cut the session off', error)
      }
    }

    return next(e)
  })

  on('classic.SubagentStop', async ($, e, next) => {
    if (isOn && e.agent_transcript_path !== '') await tell($, [{ what: 'transcript', id: e.agent_id, path: written(e.agent_transcript_path) }])

    return next(e)
  })

  on('session.compact', async ($, e, next) => {
    if (e.agentId !== undefined) {
      const id = e.agentId
      const words = isOn ? await agentKeeps($, id) : ''
      const tokens = isOn ? await tokensOf($, id) : undefined
      const done = await next(words === '' ? e : { ...e, instructions: [e.instructions, words].filter(Boolean).join('\n\n') })
      // One that is made ahead is put in place by a later one.
      if (done.skip === undefined && e.trigger !== 'precompute') {
        // Before anything is waited for: a look meanwhile would bring the old size back.
        watch.compacted(id, tokens)
        reminders.delete(id)
        compactedSince.add(id)
        await tell($, [{ what: 'compacted', id, ...(done.tokensBefore === undefined ? {} : { before: done.tokensBefore }) }])
      }

      return done
    }
    const { tokens } = (await $.session.usage()).context
    const done = await next(e)
    if (e.trigger !== 'precompute') heard = { hasPage: false, ...(done.skip === undefined ? {} : { skip: done.skip }) }
    if (!isOn || done.skip !== undefined || e.trigger === 'precompute') return done
    staleTokens = tokens
    size = null
    const text = await pageAfter($, e.trigger)
    heard = { hasPage: text !== '' }

    return text === '' ? done : { ...done, messages: [...done.messages, { role: 'user', text, toolUses: [] }] }
  })

  on('command.run', { command: 'foreman' }, async ($, e) => {
    try {
      return { text: await command($, e.args) }
    } catch (error) {
      return { text: `Not done: ${reason(error)}` }
    }
  })

  on('command.run', { command: 'foreman-terminal' }, async $ => {
    try {
      const version = await installCopy($, false)
      if (version === null) throw new Error('the program made no copy')

      return { text: terminalWords(onWindows, version) }
    } catch (error) {
      return { text: `The terminal view could not be put in place: ${reason(error)}` }
    }
  })

  // Each spelled out, so that who installs the plugin is told that it answers
  // these five and not that it may touch every call.
  on('tool.call', { tool: /^mcp__foreman__state$/ }, async ($, e) => serve($, 'state', e))
  on('tool.call', { tool: /^mcp__foreman__piece$/ }, async ($, e) => serve($, 'piece', e))
  on('tool.call', { tool: /^mcp__foreman__follow_up$/ }, async ($, e) => serve($, 'follow_up', e))
  on('tool.call', { tool: /^mcp__foreman__plan$/ }, async ($, e) => serve($, 'plan', e))
  on('tool.call', { tool: /^mcp__foreman__worker$/ }, async ($, e) => serve($, 'worker', e))
  on('tool.call', { tool: /^mcp__foreman__compact$/ }, async ($, e) => serve($, 'compact', e))
  // The session waits for what runs in the background, with its turn open. Only listened to.
  on('tool.call', { tool: 'Yield' }, async ($, e, next) => {
    if (e.agentId !== undefined || doing?.is_working !== true) return next(e)
    const { waits_since: _before, ...working } = doing
    const waiting: Doing = { ...working, waits_since: await $.clock.now() }
    doing = waiting
    try {
      return await next(e)
    } finally {
      // Its turn may have ended meanwhile, and another begun.
      if (doing === waiting) doing = working
    }
  })
  // This one is only listened to: the call goes through as it is.
  on('tool.call', { tool: /^mcp__adversarial-review__review_run$/ }, async ($, e, next) => {
    const done = await next(e)
    const { action, cwd } = e as { action?: unknown; cwd?: unknown }
    if (action !== 'start') return done

    return withUnchecked($, done, typeof cwd === 'string' ? cwd : written(await $.session.root()))
  })
}
