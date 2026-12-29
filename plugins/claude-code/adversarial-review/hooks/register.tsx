import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register, TurnUsage } from 'claude-code'

import type { Builder, Entry, FindingView, RunChoice, RunView, Severity } from '../types'
import { isRunFolder, partOf } from './costs.ts'
import type { Part } from './costs.ts'
import { HANDOFF_FOLDER, appOf, argsFor, isAdapterChat, isForChat, nameOf } from './handoff.ts'
import type { Asked, Whereabouts } from './handoff.ts'
import { folderAt, placeIn, resolveInside, rootOf, rootsAbove, windowsPath } from './paths.ts'
import { buildFor, homeFrom, isWindows, noBuildFor, programOf } from './program.ts'
import type { Job, Machine } from './program.ts'
import { OFF_WORDS, SWITCH_FILE, switchIn, switchedWords } from './switch.ts'
import { COPY_FOLDER, terminalWords } from './terminal.ts'
import {
  buildRun,
  choiceLabel,
  clip,
  configFiles,
  describeRun,
  excerpt,
  filterFindings,
  mainCheckout,
  isRunId,
  namesWorktree,
  quietMinutes,
  rule,
  reviewedIn,
  runIds,
  runningText,
  severityText,
  statusText,
  stepSelection,
} from './summary'
import {
  cycleMark,
  dropMissing,
  folderEntries,
  isAwaitedRun,
  markCounts,
  parseBuildFolders,
  reviewArgs,
  rowLabel,
  treeRows,
} from './tree'
import type { Found } from './tree'
import { TOOLS, givenBy, jobOf } from './tools.ts'
import type { ToolName } from './tools.ts'

const PANE = 'adversarial-review'
const OUTPUT = '.adversarial-review'
const POLL_MS = 2000
const WIDE = 90
const LIST_WIDTH = 36
const GUTTER = 2
const RUN_CHOICES = 8
// How many of the newest runs are looked at for being at work.
const LOOKED_AT = 24
// After how many looks at the disk it is asked again where the reviews are: 30
// seconds where the worktrees share one place, since worktrees come and go, and
// else 5 minutes, since every session does so.
const LOCATE_SHARED = 15
const LOCATE_OWN = 150
// The skill's full name, the only one Claude Code lists it under.
const REVIEW = 'adversarial-review:adversarial-review'

const NO_BUILDER: Builder = {
  step: 'closed',
  marks: {},
  open: [],
  listing: {},
  deep: false,
  root: '',
  cwd: '',
  isGit: false,
  trouble: {},
  message: '',
}

const runAtom = atom({ plugin: 'adversarial-review', key: 'run' } as const, null)
const selectedAtom = atom({ plugin: 'adversarial-review', key: 'selected' } as const, null)
const filterAtom = atom({ plugin: 'adversarial-review', key: 'filter' } as const, null)
const pickingAtom = atom({ plugin: 'adversarial-review', key: 'picking' } as const, false)
const explainingAtom = atom({ plugin: 'adversarial-review', key: 'explaining' } as const, false)
const pinnedAtom = atom({ plugin: 'adversarial-review', key: 'pinned' } as const, null)
const deletingAtom = atom({ plugin: 'adversarial-review', key: 'deleting' } as const, null)
const runsAtom = atom({ plugin: 'adversarial-review', key: 'runs' } as const, [])
const choicesAtom = atom({ plugin: 'adversarial-review', key: 'choices' } as const, [])
const excerptAtom = atom({ plugin: 'adversarial-review', key: 'excerpt' } as const, null)

const builderAtom = atom({ plugin: 'adversarial-review', key: 'builder' } as const, NO_BUILDER)

// Windows may look a new program over for some seconds before it first starts,
// and measuring a large project takes some too.
const PROGRAM_TIMEOUT_MS = 60_000

// Copying itself includes asking an older copy for its version, which may be slow to start.
const INSTALL_TIMEOUT_MS = 30_000

// The end of an agent's turn waits for this.
const COST_TIMEOUT_MS = 5_000

async function readOptional($: EngineInterface, path: string): Promise<string> {
  try {
    return await $.fs.read(path)
  } catch {
    return ''
  }
}

// Whether the file is there matters: a run from before 0.10.0 has none.
async function readIfThere($: EngineInterface, path: string): Promise<string | null> {
  return (await $.fs.exists(path)) ? await $.fs.read(path) : null
}

/**
 * Where the reviews are when the worktrees of a repository share one place:
 * their folders; the worktrees that the runs may be of; and by its folder the
 * copy that a run's reviewer read, while there is one, and what the run cost.
 */
type Places = { folders: string[]; worktrees: string[]; copies: Record<string, string>; costs: Record<string, string> }
const NO_PLACES: Places = { folders: [], worktrees: [], copies: {}, costs: {} }

/** A run on the disk: its ID, and the folder of a project that its `.adversarial-review/` lies in. */
type Spot = { id: string; above: string }

const folderOf = ({ id, above }: Spot): string => `${above}/${OUTPUT}/${id}`

/**
 * Every run there is, the newest first. The session may start in a
 * subdirectory, and the output directory sits at the repository root, so it is
 * looked for in the working directory and each one above it; unless the
 * worktrees share one place, which the program names.
 */
async function findRuns($: EngineInterface, cwd: string): Promise<Spot[]> {
  const bases = places.folders.length > 0 ? places.folders : rootsAbove(cwd).map(root => `${root}/${OUTPUT}`)
  const found = new Map<string, Spot>()
  for (const base of bases) {
    if (!(await $.fs.exists(base))) continue
    const above = base.slice(0, -OUTPUT.length - 1)
    const names = (await $.fs.list(base)).filter(entry => entry.kind === 'dir').map(entry => entry.name)
    // Of two with one name, that in the first folder.
    for (const id of runIds(names, Infinity)) if (!found.has(id)) found.set(id, { id, above })
    if (places.folders.length === 0) break
  }
  return [...found.values()].sort((a, b) => (a.id < b.id ? 1 : -1))
}

/** A run as the pane has it, with what it is of. */
async function viewOf($: EngineInterface, spot: Spot): Promise<RunView> {
  const folder = folderOf(spot)
  const runText = await $.fs.read(`${folder}/run.json`)
  const view = buildRun(runText, await $.fs.read(`${folder}/findings.jsonl`), await readOptional($, `${folder}/checks.jsonl`), spot.above, {
    gaps: await readIfThere($, `${folder}/not_checked.jsonl`),
    conclusions: await readIfThere($, `${folder}/conclusions.jsonl`),
    followed: await readIfThere($, `${folder}/followed_up.jsonl`),
  })
  const cost = costOf(folder)
  if (places.folders.length === 0 && !namesWorktree(runText)) return { ...view, folder, cost }
  const of = reviewedIn(runText, spot.above, places.worktrees)
  return { ...view, folder, cost, ...of, codeRoot: (of.isWorktreeGone ? places.copies[folder] : undefined) ?? of.root }
}

/** Whether nothing in a run has changed for longer than a reviewer is silent; the terminal view has the same rule. */
async function isAbandoned($: EngineInterface, folder: string, runText: string): Promise<boolean> {
  const changed = Math.max(0, ...(await $.fs.list(folder)).map(entry => entry.mtimeMs))
  return changed > 0 && (await $.clock.now()) - changed >= quietMinutes(runText) * 60_000
}

/** The runs at work among the newest, by their `run.json`. One that is over stays so, and is not read again. */
async function findRunning($: EngineInterface, runs: Spot[]): Promise<{ spot: Spot; runText: string }[]> {
  const running: { spot: Spot; runText: string }[] = []
  for (const spot of runs.slice(0, LOOKED_AT)) {
    const folder = folderOf(spot)
    if (overRuns.has(folder)) continue
    const runText = await readOptional($, `${folder}/run.json`)
    try {
      if (buildRun(runText, '').state !== 'running') overRuns.add(folder)
      // Of one whose chat was closed that is said for ever.
      else if (!(await isAbandoned($, folder, runText))) running.push({ spot, runText })
    } catch {
      // It is being written; the next look reads it.
    }
  }
  return running
}

// None where each worktree keeps its own reviews, or the program cannot say.
let places = NO_PLACES
// How many looks at the disk since that was asked, and whether it is to be now.
let looksSince = 0
let isDue = true
let isLocating = false
// The session's folder without links, once that is known.
let realCwd: string | null = null
// The agents of reviews that this session started, by their ID.
const agents = new Map<string, Part>()
// The folders of runs seen to be over.
const overRuns = new Set<string>()
// Those seen at work, by their folder, so that the end of each is told.
let atWork = new Map<string, Spot>()
// The run on screen where the person picked none, and the newest there was.
let shownRun = ''
let newestRun = ''
let lastSeen = ''
let lastCwd = ''
let pinnedRun: string | null = null
let pickerOpen = false
// The build of the program for this computer, or why there is none.
let programPath: string | null = null
let noProgram = 'the plugin has not started'
// The plugin's version, for the pane; empty while it is not known.
let ownVersion = ''
let onWindows = false
let homeFolder: string | undefined
// Whether the person had turned the reviews off when the session started: then
// nothing here does anything but answer `/review-pane`.
let areTurnedOff = false
// The newest run when a selection was sent, '' if there was none, or null when
// no review of it is expected. The selection is kept until its run appears.
let newestWhenSent: string | null = null
// The run last seen going, so that its start is acted on once.
let lastBusy = ''

/** A folder as the pane has it, however the host or git gave it. */
const written = (path: string): string => (onWindows ? windowsPath(path) : path)

// Whether a person is at this chat: a script's session answers no view.
let isAttended = false
let isTurnRunning = false
let isMeeting = false
// The program this chat is in, and how it began, with the session that is of.
let app = ''
let chatName = { session: '', name: '' }

/**
 * Has the review's program do a job. It starts in the plugin's folder, where it
 * lies itself: the shell's may have been deleted, as a removed worktree is, and
 * nothing starts there. The job says which folder it is about.
 */
const ask = ($: EngineInterface, job: Job, input: unknown, timeoutMs = PROGRAM_TIMEOUT_MS): Promise<unknown> =>
  programOf(async (words, text) => {
    if (programPath === null) throw new Error(noProgram)

    return $.process.run([programPath, ...words], { cwd: $.plugin.root, stdin: text, timeoutMs })
  })(job, input)

/** What is wrong, without the word `Error` before it. */
const reason = (error: unknown): string => (error instanceof Error ? error.message : String(error))

/** The version of this plugin, by its own manifest; empty where that cannot be read. */
const versionOf = async ($: EngineInterface): Promise<string> => {
  try {
    const { version } = JSON.parse(String(await $.fs.read(`${$.plugin.root}/.claude-plugin/plugin.json`))) as { version?: unknown }

    return typeof version === 'string' ? version : ''
  } catch {
    return ''
  }
}

// Which build runs here, and where the person's folder is.
async function findProgram($: EngineInterface): Promise<void> {
  let machine: Machine
  try {
    machine = await $.session.machine()
  } catch (error) {
    noProgram = `Claude Code does not say what it runs on: ${reason(error)}`
    return
  }
  ownVersion = await versionOf($)
  const build = buildFor(machine)
  onWindows = isWindows(machine)
  homeFolder = homeFrom(onWindows, { HOME: await $.env.get('HOME'), USERPROFILE: await $.env.get('USERPROFILE') })
  if (build === null) noProgram = noBuildFor(machine)
  else programPath = `${$.plugin.root}/${build}`
}

async function whereabouts($: EngineInterface): Promise<Whereabouts> {
  return {
    CLAUDE_CODE_ENTRYPOINT: await $.env.get('CLAUDE_CODE_ENTRYPOINT'),
    CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS: await $.env.get('CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS'),
    CLAUDE_CODE_CHILD_SESSION: await $.env.get('CLAUDE_CODE_CHILD_SESSION'),
    ZED_ENVIRONMENT: await $.env.get('ZED_ENVIRONMENT'),
    __CFBundleIdentifier: await $.env.get('__CFBundleIdentifier'),
  }
}

/** How this chat began. Kept once there is a prompt, as a long chat takes a while to read. */
async function nameHere($: EngineInterface, session: string): Promise<string> {
  if (chatName.session !== session || chatName.name === '') chatName = { session, name: nameOf(await $.session.messages()) }

  return chatName.name
}

/**
 * Answers a terminal view that asks which chats are open, and starts a review
 * that was handed to this one. With no view open it only lists a folder.
 */
async function meet($: EngineInterface): Promise<void> {
  if (!isAttended || programPath === null || homeFolder === undefined || isMeeting) return
  isMeeting = true
  try {
    const folder = `${homeFolder}/${HANDOFF_FOLDER}`
    if (!(await $.fs.exists(folder))) return
    const id = await $.session.id()
    const names = (await $.fs.list(folder)).map(({ name }) => name)
    if (!isForChat(names, id)) return
    const cwd = await $.session.root()
    const chat = { id, app, name: await nameHere($, id), is_busy: isTurnRunning }
    const { review } = (await ask($, ['plugin', 'meet'], { cwd, chat })) as { review: Asked | null }
    if (review !== null) await startAsked($, review)
  } catch (error) {
    // The view says when nobody answers, and takes back what nobody took.
    $.ui.log(`adversarial-review: answering a terminal view: ${reason(error)}`, { to: 'debug' })
  } finally {
    isMeeting = false
  }
}

/** Starts a review that a view handed over, once this chat is idle. */
async function startAsked($: EngineInterface, asked: Asked): Promise<void> {
  const cwd = written((await $.fs.stat(await $.session.root(), { resolve: true })).realPath ?? (await $.session.root()))
  const result = argsFor({ ...asked, root: rootOf(written(asked.root)) }, cwd)
  if ('refusal' in result) {
    $.ui.toast(result.refusal)
    return
  }
  if (asked.what.scope === 'code') expectRun()
  // Not waited for: it runs only once this chat is idle, and the view may ask
  // meanwhile. Each was handed over once, so another that waits is no reason
  // to pass this one over.
  void $.command.run({ command: REVIEW, args: result.args }).catch((error: unknown) => {
    $.ui.toast(`Could not start the review: ${String(error)}`)
  })
}

/**
 * Has the program copy itself to where the person can start it, and gives the
 * copy's version. An update replaces only a copy that is there, and gives null
 * where there is none.
 */
async function installCopy($: EngineInterface, isUpdate: boolean): Promise<string | null> {
  if (homeFolder === undefined) throw new Error('your home folder is not known')
  const folder = `${homeFolder}/.claude/adversarial-review/${COPY_FOLDER}`
  // Most people never asked for one, and nothing is run for them.
  if (isUpdate && !(await $.fs.exists(folder))) return null
  const copy = await ask($, ['plugin', 'install'], { folder, is_update: isUpdate }, INSTALL_TIMEOUT_MS)

  return (copy as { version: string } | null)?.version ?? null
}

/** /review-terminal: puts the program where it can be started from any terminal, and says how. */
async function giveTerminal($: EngineInterface): Promise<string> {
  try {
    const version = await installCopy($, false)
    if (version === null) throw new Error('the program made no copy')

    return terminalWords(onWindows, version)
  } catch (error) {
    return `The terminal view could not be put in place: ${reason(error)}`
  }
}

/** What a run cost, in words. The program follows links, so its name decides where its path is another. */
const costOf = (folder: string): string =>
  places.costs[folder] ?? Object.entries(places.costs).find(([run]) => run.split('/').at(-1) === folder.split('/').at(-1))?.[1] ?? ''

/** Has the program keep what an agent of a review used in the turn that ended, and whether that is all. */
async function keepCost($: EngineInterface, agent: string, ms: number, usage: TurnUsage | undefined, isAborted: boolean): Promise<void> {
  const part = agents.get(agent)
  if (part === undefined) return
  if (usage) {
    const { model, input_tokens: input, cache_creation_input_tokens: cache_write, cache_read_input_tokens: cache_read, output_tokens: output } = usage
    await keep($, { ...part, agent, model, input, cache_write, cache_read, output, ms: Math.round(ms) })
  }
  if (!usage || isAborted) await keep($, { ...part, agent, what: 'cut_off' })
}

/** Has the program add a line about an agent to what its review cost. */
async function keep($: EngineInterface, line: Record<string, unknown>): Promise<void> {
  try {
    await ask($, ['plugin', 'used'], line, COST_TIMEOUT_MS)
    isDue = true
  } catch (error) {
    // The review goes on without it, and says that it is not known.
    $.ui.log(`adversarial-review: what an agent used: ${reason(error)}`, { to: 'debug' })
  }
}

/** Answers one of Claude's tools with what the program says. */
async function serve($: EngineInterface, name: ToolName, call: unknown): Promise<{ result: string } | { deny: string }> {
  try {
    // Where the session started, as the person sees it: a shell's `cd` does not
    // move this, and would have a path of theirs lead elsewhere.
    const given = givenBy(call as Readonly<Record<string, unknown>>, await $.session.root())
    return { result: JSON.stringify(await ask($, jobOf(name), given)) }
  } catch (error) {
    return { deny: reason(error) }
  } finally {
    // It may be the first run here, or the setting was just changed.
    isDue = true
  }
}

// Files may be mid-write or absent; a failed tick is retried by the next
// one, so nothing here is allowed to throw out of the timer.
async function poll($: EngineInterface, given: string): Promise<void> {
  const cwd = written(given)
  const isMoved = lastCwd !== '' && lastCwd !== cwd
  lastCwd = cwd
  if (isMoved) await leaveRun($)
  looksSince += 1
  if (isDue) await locate($, cwd)
  else if (looksSince >= (places.folders.length > 0 ? LOCATE_SHARED : LOCATE_OWN)) void locate($, cwd)
  await showRuns($, cwd)
}

// The session went to another folder, as when a desktop app takes one it had
// started ahead into a project. What is known of the last folder's runs is not
// true of this one's. A selection the person is making stays.
async function leaveRun($: EngineInterface): Promise<void> {
  atWork = new Map()
  newestRun = ''
  places = NO_PLACES
  realCwd = null
  isDue = true
  newestWhenSent = null
  await putOnScreen($, null)
}

// Look where the session is now, which need not be where it started.
async function follow($: EngineInterface): Promise<void> {
  try {
    await poll($, await $.session.root())
  } catch {
    // Retried on the next tick.
  }
}

/** Asks the program where the reviews are. Without an answer they are looked for as if each worktree had its own. */
async function locate($: EngineInterface, cwd: string): Promise<void> {
  if (isLocating || programPath === null) return
  isLocating = true
  isDue = false
  looksSince = 0
  try {
    const told = (await ask($, ['plugin', 'where'], { cwd: folderAt(cwd) })) as Partial<Places>
    if (cwd !== lastCwd) return
    places = { ...NO_PLACES, ...told }
    // The program follows links, and the session may have come by one.
    realCwd = written((await $.fs.stat(folderAt(cwd), { resolve: true })).realPath ?? cwd)
  } catch (error) {
    // What was known last holds: the folder the session is in may be gone.
    $.ui.log(`adversarial-review: where the reviews are: ${reason(error)}`, { to: 'debug' })
  } finally {
    isLocating = false
  }
}

/** Whether a run is of the project the session is in, and not of another worktree. */
function isHere(runText: string, above: string, cwd: string): boolean {
  if (places.folders.length === 0) return true
  // The innermost: a worktree may lie within the main checkout.
  const around = places.worktrees.filter(root => placeIn(root, realCwd ?? cwd) !== null).sort((a, b) => b.length - a.length)
  return reviewedIn(runText, above, places.worktrees).root === around[0]
}

/**
 * The run to show: the one the person picked, else the one on screen. One that
 * starts takes its place only once that is over, and not when it ends, which
 * the person may still be about to read.
 */
function pick(runs: Spot[], running: Set<string>): Spot | undefined {
  const picked = runs.find(({ id }) => id === pinnedRun)
  const shown = runs.find(({ id }) => id === shownRun)
  const [newest] = runs
  const hasStarted = newest !== undefined && newest.id > newestRun
  newestRun = newest?.id ?? ''
  if (picked !== undefined) return picked
  const next = shown === undefined || (hasStarted && !running.has(shown.id)) ? newest : shown
  shownRun = next?.id ?? ''
  return next
}

// Act on the runs at work that are of this project. One that starts takes the
// pane from the new-review screens, and one that was sent from them ends the
// selection. A review of another worktree does neither.
async function followStarts($: EngineInterface, runs: Spot[], running: { spot: Spot; runText: string }[], cwd: string): Promise<void> {
  const awaited = await findAwaited($, runs, cwd)
  if (awaited !== undefined) {
    newestWhenSent = null
    lastBusy = awaited.id
    await update($, builderAtom, () => NO_BUILDER)
    if (pinnedRun !== null && pinnedRun !== awaited.id) {
      pinnedRun = null
      await update($, pinnedAtom, () => null)
    }
    shownRun = awaited.id
    return
  }
  const started = running.find(({ spot, runText }) => isHere(runText, spot.above, cwd))
  if (started !== undefined && started.spot.id > lastBusy) {
    lastBusy = started.spot.id
    await change($, { step: 'closed', message: '' })
  }
}

/** The run that a selection was sent for, once it is there. It may be over already. */
async function findAwaited($: EngineInterface, runs: Spot[], cwd: string): Promise<Spot | undefined> {
  if (newestWhenSent === null) return undefined
  for (const spot of runs) {
    if (spot.id <= newestWhenSent) return undefined
    const runText = await readOptional($, `${folderOf(spot)}/run.json`)
    if (runText !== '' && isAwaitedRun(newestWhenSent, buildRun(runText, '')) && isHere(runText, spot.above, cwd)) return spot
  }
  return undefined
}

// Say that a review that was at work is over, whether or not it is on screen.
async function tellEnds($: EngineInterface, running: { spot: Spot }[]): Promise<void> {
  const now = new Map(running.map(({ spot }) => [folderOf(spot), spot]))
  for (const [folder, spot] of atWork) {
    // One that was deleted ended without a word.
    if (now.has(folder) || !(await $.fs.exists(`${folder}/run.json`))) continue
    const view = await viewOf($, spot)
    if (view.state === 'running') {
      // Out of sight among many newer ones, or silent: its end is still to come.
      now.set(folder, spot)
      continue
    }
    $.ui.toast(`Adversarial review ${view.state}: ${statusText(view)}${view.worktree === '' ? '' : ` (${view.worktree})`}`)
  }
  atWork = now
}

async function showRuns($: EngineInterface, cwd: string): Promise<void> {
  try {
    const all = await findRuns($, cwd)
    const runs: Spot[] = []
    // One is made before its files are.
    for (const spot of all) {
      if (runs.length >= LOOKED_AT && spot.id !== pinnedRun && spot.id !== shownRun) continue
      if (overRuns.has(folderOf(spot)) || (await $.fs.exists(`${folderOf(spot)}/run.json`))) runs.push(spot)
    }
    const running = await findRunning($, runs)
    await followStarts($, runs, running, cwd)
    const shown = pick(runs, new Set(running.map(({ spot }) => spot.id)))
    if (shown === undefined) {
      atWork = new Map()
      $.ui.status(undefined)
      if ((await read($, runAtom)) !== null) {
        lastSeen = ''
        await update($, runAtom, () => null)
        await update($, runsAtom, () => [])
        await update($, choicesAtom, () => [])
      }
      return
    }
    // Those at work first, so that none is out of reach among many.
    const order = [...running.map(({ spot }) => spot), ...runs.filter(spot => !running.some(one => one.spot === spot))]
    const listed = order.slice(0, RUN_CHOICES)
    const views = new Map<Spot, RunView>()
    for (const { spot } of running) views.set(spot, await viewOf($, spot))
    const others = running.filter(({ spot }) => spot !== shown).length
    const view = { ...(views.get(shown) ?? (await viewOf($, shown))), othersRunning: others }
    const choices = pickerOpen ? await Promise.all(listed.map(spot => choiceOf($, spot))) : []
    const ids = listed.map(({ id }) => id)
    const snapshot = JSON.stringify([view, ids, choices])
    if (snapshot !== lastSeen) {
      lastSeen = snapshot
      await update($, runAtom, () => view)
      await update($, runsAtom, () => ids)
      await update($, choicesAtom, () => choices)
    }
    $.ui.status(runningText([...views.values()]))
    await tellEnds($, running)
  } catch {
    // Retried on the next tick.
  }
}

async function choiceOf($: EngineInterface, spot: Spot): Promise<RunChoice> {
  const folder = folderOf(spot)
  const runText = await readOptional($, `${folder}/run.json`)
  try {
    const isNamed = places.folders.length > 0 || namesWorktree(runText)
    const of = isNamed ? reviewedIn(runText, spot.above, places.worktrees).worktree : ''
    return describeRun(spot.id, runText, await readOptional($, `${folder}/findings.jsonl`), of)
  } catch {
    // A run still being written is listed by its id alone.
    return { id: spot.id, when: spot.id, standing: '', text: '', worktree: '' }
  }
}

// Make `f` the selected finding and read the code around it. The path is the
// reviewer's text, so it must resolve inside the repository before it is read.
async function select($: EngineInterface, root: string, f: FindingView | undefined): Promise<void> {
  await update($, selectedAtom, () => f?.id ?? null)
  const path = f === undefined ? null : resolveInside(root, f.file)
  if (f === undefined || path === null) {
    await update($, excerptAtom, () => null)
    return
  }
  try {
    const found = excerpt(await $.fs.read(path), f.line)
    await update($, excerptAtom, () => (found === null ? null : { id: f.id, path, line: f.line, ...found }))
  } catch {
    await update($, excerptAtom, () => null)
  }
}

async function step($: EngineInterface, root: string, list: FindingView[], selected: string | null, delta: 1 | -1) {
  const id = stepSelection(list, selected, delta)
  await select($, root, list.find(f => f.id === id))
}

async function setFilter($: EngineInterface, root: string, view: RunView, picked: Severity) {
  const current = await read($, filterAtom)
  const next = current === picked ? null : picked
  await update($, filterAtom, () => next)
  await select($, root, filterFindings(view.findings, next)[0])
}

// The chooser's rows come from reading every listed run, so that happens only
// while it is open.
async function togglePicker($: EngineInterface) {
  pickerOpen = !pickerOpen
  lastSeen = ''
  await update($, pickingAtom, () => pickerOpen)
  await poll($, lastCwd)
}

function pickerLabel(choice: RunChoice | undefined, id: string, current: boolean, width: number): string {
  return choice === undefined ? `${id}${current ? ' ◂' : ''}` : choiceLabel(choice, width, current)
}

// Deleting a run is asked for first and done on y. The program looks at the run
// once more: the pane's copy may be a poll behind a reopened one.
async function askDelete($: EngineInterface, view: RunView) {
  if (!view.closed || view.state === 'running') {
    $.ui.toast('Only a closed run can be deleted.')
    return
  }
  await update($, deletingAtom, () => view.runId)
}

async function cancelDelete($: EngineInterface) {
  await update($, deletingAtom, () => null)
}

async function confirmDelete($: EngineInterface, { folder, runId }: RunView) {
  await update($, deletingAtom, () => null)
  if (!isRunId(runId)) {
    $.ui.toast('Refused: that is not a run of this project.')
    return
  }
  try {
    // By its folder: a repository made above it since has other runs.
    await ask($, ['tool', 'delete'], { cwd: folderAt(folder.slice(0, folder.lastIndexOf(`/${OUTPUT}/`))), run: folder })
    $.ui.toast(`Deleted run ${runId}.`)
  } catch (error) {
    $.ui.toast(`Could not delete the run: ${reason(error)}.`)
    return
  }
  await switchRun($, null)
}

async function switchRun($: EngineInterface, id: string | null) {
  await putOnScreen($, id)
  await poll($, lastCwd)
}

// Take a run as the one to show, or with null the newest, and drop what was
// picked in the one before. The next look at the disk shows it.
async function putOnScreen($: EngineInterface, id: string | null) {
  pinnedRun = id
  shownRun = ''
  pickerOpen = false
  await update($, deletingAtom, () => null)
  lastSeen = ''
  await update($, pinnedAtom, () => id)
  await update($, pickingAtom, () => false)
  await update($, selectedAtom, () => null)
  await update($, excerptAtom, () => null)
  await update($, filterAtom, () => null)
}

async function change($: EngineInterface, part: Partial<Builder>): Promise<void> {
  await update($, builderAtom, builder => ({ ...(builder as Builder), ...part }))
}

async function runGit($: EngineInterface, cwd: string, args: string[], stdin?: string): Promise<string> {
  try {
    // `-C` says where; it starts where a folder is sure to be.
    const result = await $.process.run(['git', '-C', cwd, ...args], { cwd: $.plugin.root, ...(stdin === undefined ? {} : { stdin }) })
    return result.exitCode === 0 ? result.stdout : ''
  } catch {
    return ''
  }
}

async function buildFolders($: EngineInterface, root: string): Promise<string[]> {
  const likely = mainCheckout(await runGit($, root, ['rev-parse', '--git-dir', '--git-common-dir']))
  const isCheckout = likely !== '' && (await runGit($, likely, ['rev-parse', '--show-toplevel'])).trim() === likely
  const main = isCheckout ? likely : ''
  for (const path of configFiles(root, homeFolder, $.plugin.root, main)) {
    const found = parseBuildFolders(await readOptional($, path))
    if (found !== null) return found
  }
  return []
}

async function linkTarget($: EngineInterface, path: string, root: string): Promise<Found['link']> {
  try {
    const { kind, realPath } = await $.fs.stat(path, { resolve: true })
    if (realPath === undefined || !placeIn(root, written(realPath))) return 'outside'
    return kind === 'dir' ? 'folder' : 'file'
  } catch {
    // Leads nowhere, so there is nothing in the project to review.
    return 'outside'
  }
}

// Read one folder of the tree. A folder that cannot be read says so on its own
// row, and the rest of the tree still works. What was read is dropped if the
// tree has moved to another root meanwhile.
async function readFolder($: EngineInterface, folder: string): Promise<void> {
  const { root, isGit } = (await read($, builderAtom)) as Builder
  const settle = (next: (builder: Builder) => Partial<Builder>) =>
    update($, builderAtom, current => {
      const builder = current as Builder
      return builder.root === root ? { ...builder, ...next(builder) } : builder
    })
  const say = (builder: Builder, text: string) => {
    const { [folder]: _, ...others } = builder.trouble
    return text === '' ? others : { ...others, [folder]: text }
  }
  try {
    const at = folder === '' ? root : `${root}/${folder}`
    const listed = await $.fs.list(folderAt(at))
    const found = await Promise.all(
      listed.map(async ({ name, kind, isLink }): Promise<Found> => ({
        name,
        kind,
        link: isLink ? await linkTarget($, `${at}/${name}`, root) : null,
        isRepository: isGit && kind === 'dir' && name !== '.git' && (await $.fs.exists(`${at}/${name}/.git`)),
      })),
    )
    const names = listed.map(({ name }) => name)
    const paths = names.map(name => (folder === '' ? name : `${folder}/${name}`))
    const ignored = isGit ? await runGit($, folderAt(root), ['check-ignore', '-z', '--stdin'], paths.join('\0')) : ''
    const { entries, hidden } = folderEntries(found, folder, await buildFolders($, root), ignored.split('\0'))
    await settle(builder => ({
      listing: { ...builder.listing, [folder]: entries },
      marks: dropMissing(builder.marks, folder, names),
      trouble: say(builder, hidden === 0 ? '' : `${hidden} more not shown`),
    }))
  } catch {
    await settle(builder => ({ trouble: say(builder, 'cannot be read') }))
  }
}

// What a press does may fail (a prompt box that is gone, a folder that is);
// the person is told, rather than left with a key that does nothing.
async function attempt($: EngineInterface, work: () => Promise<void>): Promise<void> {
  try {
    await work()
  } catch (error) {
    $.ui.toast(`That did not work: ${String(error)}`)
  }
}

// The session's directory may be reached through a link, while git reports the
// real path, so both are resolved before one is compared with the other.
async function openTree($: EngineInterface): Promise<void> {
  const given = await $.session.root()
  const cwd = written((await $.fs.stat(given, { resolve: true })).realPath ?? given)
  const top = written((await runGit($, cwd, ['rev-parse', '--show-toplevel'])).replace(/\r?\n$/, ''))
  const at = { root: rootOf(top || cwd), cwd, isGit: top !== '' }
  await update($, builderAtom, current => {
    const builder = current as Builder
    const kept = builder.root === at.root ? builder : { ...NO_BUILDER, deep: builder.deep }
    return { ...kept, ...at, step: 'tree' as const, message: '' }
  })
  const { open } = (await read($, builderAtom)) as Builder
  for (const folder of ['', ...open]) await readFolder($, folder)
}

async function toggleFolder($: EngineInterface, folder: string): Promise<void> {
  let isOpening = false
  await update($, builderAtom, current => {
    const builder = current as Builder
    isOpening = !builder.open.includes(folder)
    const others = builder.open.filter(path => path !== folder)
    return { ...builder, open: isOpening ? [...others, folder] : others }
  })
  if (isOpening) await readFolder($, folder)
}

// The folder or file whose row was last highlighted. Pressing a key can move
// the highlight to that key's own button, which is not a row.
let highlighted: string | null = null

const ROW_KEY = /^(?:mark|open):/

async function toggleHighlighted($: EngineInterface): Promise<void> {
  const { listing } = (await read($, builderAtom)) as Builder
  const entry = Object.values(listing)
    .flat()
    .find(({ path }) => path === highlighted)
  if (entry?.isFolder) await toggleFolder($, entry.path)
  else await change($, { message: 'Move to a folder to open it.' })
}

async function toggleMark($: EngineInterface, entry: Entry): Promise<void> {
  if (entry.isFixed) {
    await change($, { message: 'A review does not follow this link. Pick what it leads to instead.' })
    return
  }
  await update($, builderAtom, current => {
    const builder = current as Builder
    return { ...builder, marks: cycleMark(builder.marks, entry.path), message: '' }
  })
}

// Run the review command. A second press while the first is on its way would
// queue a second review.
let isSending = false

async function runReview($: EngineInterface, args: string): Promise<boolean> {
  if (isSending) return false
  isSending = true
  try {
    await $.command.run({ command: REVIEW, args })
    return true
  } catch (error) {
    const message = `Could not start the review: ${String(error)}`
    $.ui.toast(message)
    await change($, { message })
    return false
  } finally {
    isSending = false
  }
}

async function startChanges($: EngineInterface): Promise<void> {
  await change($, { message: 'Answer the questions in the conversation.' })
  await runReview($, '')
}

// The arguments for the selection, or null after saying why there are none.
async function selectionArgs($: EngineInterface): Promise<string | null> {
  const { marks, deep, root, cwd } = (await read($, builderAtom)) as Builder
  const result = reviewArgs(marks, deep, root, cwd)
  if ('args' in result) return result.args
  await change($, { message: result.refusal })
  return null
}

function expectRun(): void {
  newestWhenSent = newestRun
}

async function startSelection($: EngineInterface): Promise<void> {
  const args = await selectionArgs($)
  if (args === null || isSending) return
  expectRun()
  await change($, { message: 'Sent: answer in the conversation. Your selection stays until the review starts.' })
  await runReview($, args)
}

async function editCommand($: EngineInterface): Promise<void> {
  const args = await selectionArgs($)
  if (args === null) return
  if ((await $.prompt.read()).text.trim() !== '') {
    await change($, { message: 'Your prompt has a draft; send or clear it first.' })
    return
  }
  const { isFilled } = await $.prompt.fill({ text: `/${REVIEW} ${args}` })
  if (isFilled) expectRun()
  await change($, {
    message: isFilled ? 'The command is in your prompt, to edit and send.' : 'The prompt box is busy; try again.',
  })
}

// The program finds the editor, and opens only a file inside the project.
async function openInEditor($: EngineInterface, root: string, f: FindingView | undefined): Promise<void> {
  if (f === undefined) return
  try {
    await ask($, ['plugin', 'open'], { root: folderAt(root), file: f.file, line: Math.max(0, Math.trunc(f.line)) })
  } catch (error) {
    $.ui.toast(`Not opened: ${reason(error)}.`)
  }
}

/** Whether the person turned the reviews off. Where that cannot be told they are on. */
async function areSwitchedOff($: EngineInterface): Promise<boolean> {
  try {
    return homeFolder !== undefined && (await $.fs.exists(`${homeFolder}/${SWITCH_FILE}`))
  } catch {
    return false
  }
}

/** /review-pane on, /review-pane off: turns the reviews on or off for good, from the next session or reload on. */
async function turn($: EngineInterface, to: 'on' | 'off'): Promise<string> {
  try {
    if (homeFolder === undefined) throw new Error('your home folder is not known')
    const file = `${homeFolder}/${SWITCH_FILE}`
    if (to === 'off') await $.fs.write(file, '')
    else if (await $.fs.exists(file)) await $.fs.remove(file)

    return switchedWords(to, areTurnedOff)
  } catch (error) {
    return `The reviews could not be turned ${to}: ${reason(error)}`
  }
}

export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    await findProgram($)
    areTurnedOff = await areSwitchedOff($)
    if (areTurnedOff) {
      await $.command.register({ name: 'review-pane', description: 'The reviews are turned off: /review-pane on turns them on' })
      // Open from before the plugin was loaded again.
      if ((await $.ui.panes()).some(pane => pane.id === PANE)) await $.ui.close({ id: PANE })

      return next(e)
    }
    await $.command.register({
      name: 'review-pane',
      description: 'Show the findings of the latest /adversarial-review run, or start a new one; off and on turn the reviews off or on',
    })
    await $.command.register({
      name: 'review-terminal',
      description: 'Put the terminal view of reviews on this computer and show how to start it',
    })
    const env = await whereabouts($)
    app = appOf(env)
    // A desktop app or a phone may have been attached since before the plugin was loaded again.
    isAttended = e.isInteractive || isAdapterChat(env) || (await $.session.surfaces()).length > 0
    // Left to run: asking the old copy its version may take seconds. The next
    // session tries again, and the person did not ask for this one.
    if (programPath !== null) {
      void installCopy($, true).catch((error: unknown) => {
        $.ui.log(`adversarial-review: updating the terminal's copy: ${reason(error)}`, { to: 'debug' })
      })
    }
    for (const { name, description, inputSchema } of TOOLS) {
      // Behind ToolSearch: a session without a review does not carry them.
      await $.tool.register({ name, description, inputSchema: { ...inputSchema }, isDeferred: true })
    }
    $.clock.every(POLL_MS, () => {
      void follow($)
      void meet($)
    })

    return next(e)
  })

  // A person comes to a session that was started ahead of them.
  on('session.attach', async (_$, e, next) => {
    isAttended = true

    return next(e)
  })

  on('turn.start', async (_$, e, next) => {
    // An agent in the background starts turns while the chat is idle too.
    if (e.agentId === undefined) isTurnRunning = true

    return next(e)
  })

  on('turn.complete', async ($, e, next) => {
    // The end of an agent's turn says nothing of the chat's own.
    if (e.agentId === undefined) isTurnRunning = false
    // Before the session learns of the end, so that the cost is there when it
    // ends the review.
    else await keepCost($, e.agentId, e.durationMs, e.usage, e.isAborted)

    return next(e)
  })

  on('agent.spawn', async ($, e, next) => {
    if (areTurnedOff) return next(e)
    const parent = e.parentAgentId === undefined ? undefined : agents.get(e.parentAgentId)
    const part = partOf(e.prompt) ?? (parent === undefined ? null : { run: parent.run, role: 'helper' as const })
    const started = await next(e)
    if (part !== null && 'agentId' in started && started.agentId !== undefined) {
      agents.set(started.agentId, part)
      // Should its end never come, the review says that something is missing.
      await keep($, { ...part, agent: started.agentId, what: 'began' })
    }

    return started
  })

  // Of two reviews of one state neither is to see the other. The program looks
  // in the agent's transcript for the other's name, and at nothing else.
  on('classic.SubagentStop', async ($, e, next) => {
    const part = agents.get(e.agent_id)
    if (part !== undefined && e.agent_transcript_path !== '') {
      try {
        await ask($, ['plugin', 'saw'], { run: part.run, transcript: written(e.agent_transcript_path) }, COST_TIMEOUT_MS)
      } catch (error) {
        // The comparison says that nobody looked.
        $.ui.log(`adversarial-review: what an agent saw: ${reason(error)}`, { to: 'debug' })
      }
    }

    return next(e)
  })

  on('command.run', { command: 'review-terminal' }, async $ => ({ text: await giveTerminal($) }))

  // Each spelled out, so that who installs the plugin is told that it answers
  // these five and not that it may touch every call.
  on('tool.call', { tool: /^mcp__adversarial-review__review_start$/ }, async ($, e) => {
    if ((e as { agentId?: string }).agentId !== undefined) {
      return { deny: 'only the session itself starts a review, and no agent of it: say in your answer that one is wanted' }
    }
    return serve($, 'review_start', e)
  })
  on('tool.call', { tool: /^mcp__adversarial-review__review_target$/ }, async ($, e) => serve($, 'review_target', e))
  on('tool.call', { tool: /^mcp__adversarial-review__review_run$/ }, async ($, e) => serve($, 'review_run', e))
  on('tool.call', { tool: /^mcp__adversarial-review__review_note$/ }, async ($, e) => {
    const { agentId, run } = e as { agentId?: string; run?: unknown }
    const answer = await serve($, 'review_note', e)
    // One that was started before the plugin was loaded again.
    if (agentId !== undefined && 'result' in answer && !agents.has(agentId) && isRunFolder(run)) agents.set(agentId, { run, role: 'reviewer' })

    return answer
  })
  on('tool.call', { tool: /^mcp__adversarial-review__review_delete$/ }, async ($, e) => serve($, 'review_delete', e))

  on('command.run', { command: 'review-pane' }, async ($, e) => {
    const to = switchIn(e.args)
    if (to !== null) return { text: await turn($, to) }
    if (areTurnedOff) return { text: OFF_WORDS }
    await poll($, await $.session.root())
    // `focus` is a request the surface may refuse; the pane says so below when it does.
    await $.ui.open({ id: PANE, title: 'Adversarial review', focus: true, closeOnEscape: true })

    return { text: 'Adversarial review pane opened.' }
  })

  on('ui.focus', { component: 'Pane', requestId: PANE }, ($, e, next) => {
    if (e.element !== undefined && ROW_KEY.test(e.element)) highlighted = e.element.replace(ROW_KEY, '')
    return next(e)
  })

  on('ui.render', { component: 'Pane', requestId: PANE }, async ($, e) => {
    const { Box, Button, Code, Text } = $.ui.resolve(e)
    const view = (await read($, runAtom)) as RunView | null
    const selected = await read($, selectedAtom)
    const filter = await read($, filterAtom)
    const picking = await read($, pickingAtom)
    const runs = await read($, runsAtom)
    const choices = (await read($, choicesAtom)) as RunChoice[]
    const deleting = await read($, deletingAtom)
    const explaining = await read($, explainingAtom)
    const shownExcerpt = await read($, excerptAtom)

    const builder = (await read($, builderAtom)) as Builder
    const focusHint = !e.props.isFocused && (
      <Text dimColor>Keys are off: press ctrl+x then tab to use them (esc returns).</Text>
    )

    if (builder.step === 'tree') {
      const counts = markCounts(builder.marks)
      return (
        <Box flexDirection="column">
          <Text bold>
            Choose what to review: {counts.picked} picked · {counts.excluded} excluded
          </Text>
          <Text dimColor>Enter on a name: pick, exclude, unset. o: open or close that folder.</Text>
          <Box flexWrap="wrap" columnGap={2}>
            <Button
              plain
              key="toggle"
              hotkey="o"
              label="open/close folder"
              onPress={() => attempt($, () => toggleHighlighted($))}
            />
            <Button plain hotkey="s" label="start" onPress={() => attempt($, () => startSelection($))} />
            <Button plain hotkey="e" label="edit command" onPress={() => attempt($, () => editCommand($))} />
            <Button
              plain
              hotkey="d"
              label={builder.deep ? 'deep on' : 'deep off'}
              onPress={() =>
                update($, builderAtom, current => ({ ...(current as Builder), deep: !(current as Builder).deep }))
              }
            />
            <Button plain hotkey="c" label="clear" onPress={() => change($, { marks: {}, message: '' })} />
            <Button plain hotkey="w" label="back" onPress={() => change($, { step: 'choose', message: '' })} />
          </Box>
          {focusHint}
          {builder.message !== '' && <Text bold>{builder.message}</Text>}
          <Text dimColor>{rule(e.props.bodyColumns)}</Text>
          {treeRows(builder.listing, builder.open, builder.marks, builder.isGit).map(row => {
            const { path, isFolder } = row.entry
            const notes = [row.entry.note, builder.trouble[path] ?? ''].filter(text => text !== '').join('; ')
            // The name comes first; a note takes the room that is left.
            const label = rowLabel(row, Math.max(10, e.props.bodyColumns - (isFolder && path !== '' ? 9 : 1)))
            const room = e.props.bodyColumns - label.length - (isFolder && path !== '' ? 11 : 2)
            const note = notes === '' || room < 8 ? '' : `(${clip(notes, room - 2)})`
            return (
              <Box key={`row:${path}`} columnGap={1}>
                <Button
                  plain
                  key={`mark:${path}`}
                  label={label}
                  onPress={() => toggleMark($, row.entry)}
                />
                {isFolder && path !== '' && (
                  <Button
                    plain
                    key={`open:${path}`}
                    label={row.isOpen ? '▾ close' : '▸ open'}
                    onPress={() => toggleFolder($, path)}
                  />
                )}
                {note !== '' && <Text dimColor>{note}</Text>}
              </Box>
            )
          })}
        </Box>
      )
    }

    if (view === null || builder.step === 'choose') {
      return (
        <Box flexDirection="column">
          <Text bold>New review</Text>
          {view === null && (
            <Text dimColor>
              {lastCwd.startsWith('//')
                ? 'Claude Code lets no plugin read a shared folder, so reviews of this project are not shown here.'
                : 'No review has been run here yet.'}
            </Text>
          )}
          <Button plain hotkey="b" label="changes: a branch, or uncommitted work" onPress={() => attempt($, () => startChanges($))} />
          <Button plain hotkey="f" label="files and folders, as they stand" onPress={() => attempt($, () => openTree($))} />
          {view !== null && (
            <Button plain hotkey="w" label="back to the last review" onPress={() => change($, { step: 'closed' })} />
          )}
          {focusHint}
          {builder.message !== '' && <Text bold>{builder.message}</Text>}
          {ownVersion !== '' && <Text dimColor>{`adversarial-review ${ownVersion}`}</Text>}
        </Box>
      )
    }

    const root = view.root
    const list = filterFindings(view.findings, filter)
    const wide = e.props.bodyColumns >= WIDE
    // A Button draws two brackets and their padding around its label.
    const labelWidth = Math.max(10, (wide ? LIST_WIDTH : e.props.bodyColumns) - 6)
    const room = Math.max(3, (e.viewport?.rows ?? 24) - 14)
    const shown = list.slice(0, room)
    const detail = list.find(f => f.id === selected)
    const { high, medium, low } = view.counts
    const mark = (picked: Severity, name: string) => (filter === picked ? `${name} ●` : name)

    const header = (
      <Box flexDirection="column">
        <Text bold>Run {view.runId}</Text>
        {runs.length > 1 && <Text dimColor>Press r to switch to another review ({runs.length} recent).</Text>}
        <Text dimColor>
          {view.review} · {view.variant} · {view.mode} · {view.closed ? 'closed' : view.state} · {view.checks} checks
        </Text>
        {view.worktree !== '' && <Text dimColor>Worktree {view.worktree}</Text>}
        {view.isWorktreeGone && (
          <Text bold>
            {view.codeRoot === view.root
              ? 'Its worktree is gone. Files are shown from the main checkout, and may differ.'
              : 'Its worktree is gone. Code is shown as it was reviewed; o opens the main checkout’s file, which may differ.'}
          </Text>
        )}
        {view.othersRunning > 0 && <Text bold>{`${view.othersRunning} more running; r lists them.`}</Text>}
        {view.reviewer !== '' && <Text dimColor>{view.reviewer}</Text>}
        {view.cost !== '' && <Text dimColor>{view.cost}</Text>}
        <Text>
          {high} high · {medium} medium · {low} low{view.older > 0 ? ` · ${view.older} older than the change` : ''}
        </Text>
        {view.movedOn !== '' && <Text bold>{view.movedOn}</Text>}
        {view.conclusion !== '' && <Text bold>{view.conclusion}</Text>}
        {explaining && view.reasons.map((why, at) => <Text key={`why:${at}`}>{why}</Text>)}
        {view.gaps.some(gap => gap.followedUp === undefined) && (
          <Text bold={explaining} dimColor={!explaining}>
            {`${view.gaps.filter(gap => gap.followedUp === undefined).length} not checked`}
          </Text>
        )}
        {explaining &&
          view.gaps.map(({ what, why, followedUp }, at) => (
            <Box key={`gap:${at}`}>
              <Box flexShrink={0}>
                <Text>{'– '}</Text>
              </Box>
              <Box flexDirection="column">
                <Text>{what}</Text>
                <Text dimColor>{why}</Text>
                {followedUp !== undefined && <Text dimColor>{`Followed up: ${followedUp}`}</Text>}
              </Box>
            </Box>
          ))}
        {view.unreadable > 0 && (
          <Text bold>{`${view.unreadable} finding${view.unreadable === 1 ? '' : 's'} could not be read; see findings.jsonl.`}</Text>
        )}
      </Box>
    )

    const keys = (
      <Box flexWrap="wrap" columnGap={2}>
        <Button plain hotkey="n" label="next" onPress={() => step($, view.codeRoot, list, selected, 1)} />
        <Button plain hotkey="p" label="prev" onPress={() => step($, view.codeRoot, list, selected, -1)} />
        <Button plain hotkey="h" label={mark('high', 'high')} onPress={() => setFilter($, view.codeRoot, view, 'high')} />
        <Button plain hotkey="m" label={mark('medium', 'medium')} onPress={() => setFilter($, view.codeRoot, view, 'medium')} />
        <Button plain hotkey="l" label={mark('low', 'low')} onPress={() => setFilter($, view.codeRoot, view, 'low')} />
        <Button plain hotkey="o" label="open" onPress={() => openInEditor($, root, detail)} />
        {view.reasons.length + view.gaps.length > 0 && (
          <Button
            plain
            key="why"
            hotkey="c"
            label={explaining ? 'hide why' : 'why'}
            onPress={() => update($, explainingAtom, current => !current)}
          />
        )}
        <Button plain hotkey="r" label="runs" onPress={() => togglePicker($)} />
        <Button plain hotkey="w" label="new review" onPress={() => change($, { step: 'choose', message: '' })} />
        {view.closed && view.state !== 'running' && deleting === null && (
          <Button plain hotkey="x" label="delete run" onPress={() => askDelete($, view)} />
        )}
      </Box>
    )

    const picker = (
      <Box flexDirection="column">
        <Text bold>Reviews</Text>
        <Text dimColor>Press 0-9 to open one, r to close this list.</Text>
        <Button plain hotkey="0" label="latest" onPress={() => switchRun($, null)} />
        {runs.map((id, i) => (
          <Button
            plain
            key={id}
            hotkey={String(i + 1)}
            label={pickerLabel(choices.find(c => c.id === id), id, id === view.runId, e.props.bodyColumns - 10)}
            onPress={() => switchRun($, id)}
          />
        ))}
      </Box>
    )

    const full = e.props.bodyColumns
    const detailWidth = wide ? full - LIST_WIDTH - GUTTER : full
    const divider = <Text dimColor>{rule(full)}</Text>
    const subDivider = <Text dimColor>{rule(detailWidth)}</Text>

    // flexShrink 0: in a row the list would otherwise be squeezed by the
    // detail text, and its buttons would wrap.
    const findings = (
      <Box flexDirection="column" width={wide ? LIST_WIDTH : undefined} flexShrink={0}>
        {view.findings.length === 0 && <Text dimColor>No findings yet.</Text>}
        {view.findings.length > 0 && list.length === 0 && <Text dimColor>None at this severity.</Text>}
        {shown.map(f => (
          <Button
            key={f.id}
            label={clip(
              `${f.id === selected ? '▸' : ' '} ${f.severity.charAt(0).toUpperCase()} ${f.id} ${f.isOlder ? '(older) ' : ''}${f.summary}`,
              labelWidth,
            )}
            onPress={() => select($, view.codeRoot, f)}
          />
        ))}
        {list.length > shown.length && (
          <Text dimColor>{list.length - shown.length} more; the report lists them all.</Text>
        )}
      </Box>
    )

    const where = detail === undefined ? '' : `${detail.file}${detail.line > 0 ? `:${detail.line}` : ''}`
    const code = shownExcerpt !== null && detail !== undefined && shownExcerpt.id === detail.id ? shownExcerpt : null
    // The cited line is its own block, marked, so it stands out from the
    // lines around it; each block keeps the file's own line numbers.
    const codeBlock =
      code === null ? null : (
        <Box flexDirection="column">
          {code.before !== '' && (
            <Box paddingLeft={2}>
              <Code source={code.before} path={code.path} startLine={code.startLine} wrap="truncate-end" />
            </Box>
          )}
          <Box>
            <Text bold>▸ </Text>
            <Code source={code.cited} path={code.path} startLine={code.line} wrap="truncate-end" />
          </Box>
          {code.after !== '' && (
            <Box paddingLeft={2}>
              <Code source={code.after} path={code.path} startLine={code.line + 1} wrap="truncate-end" />
            </Box>
          )}
        </Box>
      )

    const body =
      detail === undefined ? (
        <Text dimColor>{list.length > 0 ? 'Press n, or pick a finding.' : ''}</Text>
      ) : (
        <Box flexDirection="column" flexGrow={1}>
          <Text bold>{detail.summary}</Text>
          <Text dimColor>
            {severityText(detail)} · {detail.dimension} · {detail.verdict}
            {detail.isOlder ? ' · older than the change' : ''}
            {detail.isUnverified ? ' · not verified' : ''} · {detail.status}
          </Text>
          <Text dimColor>{where}</Text>
          {detail.status !== 'open' && detail.resolution !== '' && <Text>{detail.resolution}</Text>}
          {detail.settledCommand !== '' && (
            <Box flexDirection="column">
              <Text dimColor>Settled by running</Text>
              <Text>{detail.settledCommand}</Text>
              <Text dimColor>which showed</Text>
              <Text>{detail.settledShowed}</Text>
            </Box>
          )}
          {codeBlock !== null && subDivider}
          {codeBlock}
          {subDivider}
          <Text>{detail.failureScenario}</Text>
          {detail.evidence !== '' && (
            <Box flexDirection="column">
              {subDivider}
              <Text bold>Evidence</Text>
              <Text>{detail.evidence}</Text>
            </Box>
          )}
          {detail.alsoAt.length > 0 && (
            <Box flexDirection="column">
              {subDivider}
              <Text bold>Also at</Text>
              {detail.alsoAt.map(place => (
                <Text key={place}>• {place}</Text>
              ))}
            </Box>
          )}
        </Box>
      )

    return (
      <Box flexDirection="column">
        {header}
        {divider}
        {keys}
        {focusHint}
        {divider}
        {deleting !== null && (
          <Box flexDirection="column">
            <Text bold>Delete closed run {deleting}?</Text>
            <Text dimColor>This removes its folder, findings and report. It cannot be undone.</Text>
            <Box columnGap={2}>
              <Button plain hotkey="y" label="delete" onPress={() => confirmDelete($, view)} />
              <Button plain hotkey="x" label="cancel" onPress={() => cancelDelete($)} />
            </Box>
          </Box>
        )}
        {deleting !== null && divider}
        {picking && picker}
        {picking && divider}
        {wide ? (
          <Box columnGap={GUTTER}>
            {findings}
            {body}
          </Box>
        ) : (
          <Box flexDirection="column">
            {findings}
            {detail !== undefined && divider}
            {body}
          </Box>
        )}
      </Box>
    )
  })
}
