import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register } from 'claude-code'

import type { Builder, Entry, FindingView, RunChoice, RunView, Severity } from '../types'
import { HANDOFF_FOLDER, appOf, argsFor, isAdapterChat, isForChat, nameOf } from './handoff.ts'
import type { Asked, Whereabouts } from './handoff.ts'
import { folderAt, placeIn, resolveInside, rootOf, rootsAbove, windowsPath } from './paths.ts'
import { buildFor, homeFrom, isWindows, noBuildFor, programOf } from './program.ts'
import type { Job, Machine } from './program.ts'
import { COPY_FOLDER, terminalWords } from './terminal.ts'
import {
  buildRun,
  choiceLabel,
  clip,
  configFiles,
  describeRun,
  excerpt,
  filterFindings,
  isRunId,
  rule,
  runIds,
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
import type { Said } from './summary'
import { TOOLS, givenBy, jobOf } from './tools.ts'
import type { ToolName } from './tools.ts'

const PANE = 'adversarial-review'
const OUTPUT = '.adversarial-review'
const POLL_MS = 2000
const WIDE = 90
const LIST_WIDTH = 36
const GUTTER = 2
const RUN_CHOICES = 8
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
const busyAtom = atom({ plugin: 'adversarial-review', key: 'busy' } as const, false)

// Windows may look a new program over for some seconds before it first starts,
// and measuring a large project takes some too.
const PROGRAM_TIMEOUT_MS = 60_000

// Copying itself includes asking an older copy for its version, which may be slow to start.
const INSTALL_TIMEOUT_MS = 30_000

type Files = {
  root: string
  runText: string
  findingsText: string
  checksText: string
  said: Said
  runs: string[]
  // The newest run's run.json, whichever run is on screen; '' if unreadable.
  newestText: string
  // Each listed run's run.json and findings.jsonl; read only while the chooser is open.
  summaries: [string, string, string][]
}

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

// The session may start in a subdirectory, and the output directory sits at the
// repository root, so look in the working directory and each one above it.
async function readRun($: EngineInterface, cwd: string, pinned: string | null): Promise<Files | null> {
  for (const root of rootsAbove(cwd)) {
    const base = `${root}/${OUTPUT}`
    if (!(await $.fs.exists(base))) continue
    const entries = await $.fs.list(base)
    const runs = runIds(
      entries.filter(entry => entry.kind === 'dir').map(entry => entry.name),
      RUN_CHOICES,
    )
    // A pinned or current run that is gone (deleted here or elsewhere) gives
    // way to the newest one left.
    const wanted = [pinned ?? '', (await readOptional($, `${base}/current`)).trim(), runs[0] ?? '']
    let runId = ''
    for (const id of wanted) {
      if (id !== '' && (await $.fs.exists(`${base}/${id}/run.json`))) {
        runId = id
        break
      }
    }
    if (runId === '') return null
    const summaries: [string, string, string][] = []
    if (pickerOpen) {
      for (const id of runs) {
        summaries.push([id, await readOptional($, `${base}/${id}/run.json`), await readOptional($, `${base}/${id}/findings.jsonl`)])
      }
    }
    return {
      root,
      runs,
      summaries,
      runText: await $.fs.read(`${base}/${runId}/run.json`),
      findingsText: await $.fs.read(`${base}/${runId}/findings.jsonl`),
      checksText: await readOptional($, `${base}/${runId}/checks.jsonl`),
      said: {
        gaps: await readIfThere($, `${base}/${runId}/not_checked.jsonl`),
        conclusions: await readIfThere($, `${base}/${runId}/conclusions.jsonl`),
      },
      newestText: await readOptional($, `${base}/${runs[0] ?? runId}/run.json`),
    }
  }
  return null
}

let wasRunning = false
let lastSeen = ''
let lastCwd = ''
let pinnedRun: string | null = null
let pickerOpen = false
// The build of the program for this computer, or why there is none.
let programPath: string | null = null
let noProgram = 'the plugin has not started'
let onWindows = false
let homeFolder: string | undefined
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

// Which build runs here, and where the person's folder is.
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
  if (asked.what.scope === 'code') await expectRun($)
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

/** Answers one of Claude's tools with what the program says. */
async function serve($: EngineInterface, name: ToolName, call: unknown): Promise<{ result: string } | { deny: string }> {
  try {
    // Where the session started, as the person sees it: a shell's `cd` does not
    // move this, and would have a path of theirs lead elsewhere.
    const given = givenBy(call as Readonly<Record<string, unknown>>, await $.session.root())
    return { result: JSON.stringify(await ask($, jobOf(name), given)) }
  } catch (error) {
    return { deny: reason(error) }
  }
}

// Files may be mid-write or absent; a failed tick is retried by the next
// one, so nothing here is allowed to throw out of the timer.
async function poll($: EngineInterface, given: string): Promise<void> {
  const cwd = written(given)
  const isMoved = lastCwd !== '' && lastCwd !== cwd
  lastCwd = cwd
  if (isMoved) await leaveRun($)
  // Following a run that was waited for changes which one is shown.
  if (await showRun($, cwd)) await showRun($, cwd)
}

// The session went to another folder, as when a desktop app takes one it had
// started ahead into a project. What is known of the last folder's runs is not
// true of this one's. A selection the person is making stays.
async function leaveRun($: EngineInterface): Promise<void> {
  wasRunning = false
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

// Act on the newest run, whichever is on screen. A review in progress takes the
// pane from the new-review screens, and one that was sent from them ends the
// selection. True when the run on screen has to change.
async function followNewest($: EngineInterface, newestText: string): Promise<boolean> {
  if (newestText === '') return false
  const newest = buildRun(newestText, '')
  const isBusy = newest.state === 'running'
  if ((await read($, busyAtom)) !== isBusy) await update($, busyAtom, () => isBusy)
  if (isAwaitedRun(newestWhenSent, newest)) {
    newestWhenSent = null
    lastBusy = newest.runId
    await update($, builderAtom, () => NO_BUILDER)
    if (pinnedRun === null || pinnedRun === newest.runId) return false
    pinnedRun = null
    await update($, pinnedAtom, () => null)
    return true
  }
  if (isBusy && lastBusy !== newest.runId) {
    lastBusy = newest.runId
    await change($, { step: 'closed', message: '' })
  }
  return false
}

async function showRun($: EngineInterface, cwd: string): Promise<boolean> {
  try {
    const files = await readRun($, cwd, pinnedRun)
    if (files === null) {
      $.ui.status(undefined)
      if ((await read($, runAtom)) !== null) {
        lastSeen = ''
        await update($, runAtom, () => null)
        await update($, runsAtom, () => [])
        await update($, choicesAtom, () => [])
        await update($, busyAtom, () => false)
      }
      return false
    }
    if (await followNewest($, files.newestText)) return true
    const view = buildRun(files.runText, files.findingsText, files.checksText, files.root, files.said)
    const choices = files.summaries.flatMap(([id, runText, findingsText]): RunChoice[] => {
      try {
        return [describeRun(id, runText, findingsText)]
      } catch {
        // A run still being written is listed by its id alone.
        return [{ id, when: id, standing: '', text: '' }]
      }
    })
    const snapshot = JSON.stringify([view, files.runs, choices])
    if (snapshot !== lastSeen) {
      lastSeen = snapshot
      await update($, runAtom, () => view)
      await update($, runsAtom, () => files.runs)
      await update($, choicesAtom, () => choices)
    }
    if (view.state === 'running') {
      wasRunning = true
      $.ui.status(statusText(view))
    } else {
      $.ui.status(undefined)
      if (wasRunning) {
        wasRunning = false
        $.ui.toast(`Adversarial review ${view.state}: ${statusText(view)}`)
      }
    }
  } catch {
    // Retried on the next tick.
  }
  return false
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

async function confirmDelete($: EngineInterface, root: string, runId: string) {
  await update($, deletingAtom, () => null)
  if (!isRunId(runId)) {
    $.ui.toast('Refused: that is not a run of this project.')
    return
  }
  try {
    // By its folder: a repository made above it since has other runs.
    await ask($, ['tool', 'delete'], { cwd: folderAt(root), run: `${root}/${OUTPUT}/${runId}` })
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
  for (const path of configFiles(root, homeFolder, $.plugin.root)) {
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

async function expectRun($: EngineInterface): Promise<void> {
  newestWhenSent = ((await read($, runsAtom)) as string[])[0] ?? ''
}

async function startSelection($: EngineInterface): Promise<void> {
  const args = await selectionArgs($)
  if (args === null || isSending) return
  await expectRun($)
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
  if (isFilled) await expectRun($)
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

export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    await $.command.register({
      name: 'review-pane',
      description: 'Show the findings of the latest /adversarial-review run, or start a new one',
    })
    await $.command.register({
      name: 'review-terminal',
      description: 'Put the terminal view of reviews on this computer and show how to start it',
    })
    await findProgram($)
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
    isTurnRunning = true

    return next(e)
  })

  on('turn.complete', async (_$, e, next) => {
    // A subagent's turn ends within one of the chat's own.
    if (e.agentId === undefined) isTurnRunning = false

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
  on('tool.call', { tool: /^mcp__adversarial-review__review_note$/ }, async ($, e) => serve($, 'review_note', e))
  on('tool.call', { tool: /^mcp__adversarial-review__review_delete$/ }, async ($, e) => serve($, 'review_delete', e))

  on('command.run', { command: 'review-pane' }, async $ => {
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
    const isOffered = !(await read($, busyAtom))
    const focusHint = !e.props.isFocused && (
      <Text dimColor>Keys are off: press ctrl+x then tab to use them (esc returns).</Text>
    )

    if (isOffered && builder.step === 'tree') {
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

    if (view === null || (isOffered && builder.step === 'choose')) {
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
        {view.reviewer !== '' && <Text dimColor>{view.reviewer}</Text>}
        <Text>
          {high} high · {medium} medium · {low} low
        </Text>
        {view.movedOn !== '' && <Text bold>{view.movedOn}</Text>}
        {view.conclusion !== '' && <Text bold>{view.conclusion}</Text>}
        {explaining && view.reasons.map((why, at) => <Text key={`why:${at}`}>{why}</Text>)}
        {view.gaps.length > 0 && (
          <Text bold={explaining} dimColor={!explaining}>
            {`${view.gaps.length} not checked`}
          </Text>
        )}
        {explaining &&
          view.gaps.map(({ what, why }, at) => (
            <Box key={`gap:${at}`}>
              <Box flexShrink={0}>
                <Text>{'– '}</Text>
              </Box>
              <Box flexDirection="column">
                <Text>{what}</Text>
                <Text dimColor>{why}</Text>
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
        <Button plain hotkey="n" label="next" onPress={() => step($, root, list, selected, 1)} />
        <Button plain hotkey="p" label="prev" onPress={() => step($, root, list, selected, -1)} />
        <Button plain hotkey="h" label={mark('high', 'high')} onPress={() => setFilter($, root, view, 'high')} />
        <Button plain hotkey="m" label={mark('medium', 'medium')} onPress={() => setFilter($, root, view, 'medium')} />
        <Button plain hotkey="l" label={mark('low', 'low')} onPress={() => setFilter($, root, view, 'low')} />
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
        {isOffered && (
          <Button plain hotkey="w" label="new review" onPress={() => change($, { step: 'choose', message: '' })} />
        )}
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
              `${f.id === selected ? '▸' : ' '} ${f.severity.charAt(0).toUpperCase()} ${f.id} ${f.summary}`,
              labelWidth,
            )}
            onPress={() => select($, root, f)}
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
              <Button plain hotkey="y" label="delete" onPress={() => confirmDelete($, root, deleting)} />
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
