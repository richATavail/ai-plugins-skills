/**
 * The ledger pane: the outstanding decisions and beads of the session's
 * work, organized as all projects → project → topic → ledger session, and
 * kept across sessions in one SQLite database (`store.ts`).
 *
 * Items arrive three ways: `bd` commands any loop of the session runs
 * (beads), the AskUserQuestion dialog (decisions, answered or not), and
 * the `record_decision` tool Claude calls for decisions raised in prose.
 * Each is written to the ledger session this Claude Code session is
 * linked to. The person browses the tiers, works the items, and files
 * sessions under topics from the pane; what they change there is told to
 * Claude with their next prompt. Claude reads the items back with the
 * `query_ledger` tool.
 *
 * Every capture hook runs the tool first and records afterwards, and a
 * failure to record is logged and shown in the pane, never raised: a
 * broken ledger must not block, alter or fail a tool call.
 */
import { atom, read, update } from 'claude-code'
import type { EngineInterface, PromptOrigin, Register } from 'claude-code'

import type {
  ClearTarget,
  CommandRunner,
  DecisionItem,
  IssueState,
  Item,
  ItemKey,
  Naming,
  RowKey,
  SessionKey,
  TierPath,
  TopicKey,
} from '../types'
import { BEADS } from './beads'
import { askedQuestions, topicAnswer } from './capture'
import {
  PROMPT_SECTION,
  TOOL_SCHEMA,
  answerLine,
  answerPlace,
  answerText,
  replyText,
  clip,
  dayLabel,
  decisionDetail,
  draftedReply,
  isCarriedOver,
  isOutstanding,
  noteText,
  projectName,
  projectNamed,
  promotionDescription,
  namedAfter,
  rowLabel,
  topicInstruction,
  toolRequest,
  wrapDetail,
} from './model'
import { QUERY_SCHEMA, decisionAnswer, queryAnswer, queryRequest } from './query'
import * as store from './store'
import type { BeadState, Ledger, Runner } from './store'
import {
  breadcrumb,
  clearQuestion,
  clearSummary,
  countsOf,
  homePath,
  isLive,
  isSameRow,
  moveTarget,
  parentPath,
  pathOf,
  recentTopics,
  tierView,
} from './tiers'
import type { MoveTarget } from './tiers'

const PANE = 'ledger'
const TOOL = 'record_decision'
const TOOL_NAME = 'mcp__ledger-pane__record_decision'
const TOOL_PATTERN = /^mcp__ledger-pane__record_decision$/
const QUERY_TOOL = 'query_ledger'
const QUERY_TOOL_PATTERN = /^mcp__ledger-pane__query_ledger$/
const SECTION_ID = 'ledger-pane:decisions'
const DB_FOLDER = '.claude/ledger-pane'
const SQLITE_TIMEOUT_MS = 15_000
const BD_TIMEOUT_MS = 15_000
const DAY_MS = 86_400_000
// A Button draws two brackets and their padding around its label.
const BUTTON_CHROME = 6
// The topic pickers number their choices with the digit hotkeys.
const PICKABLE = 9

/**
 * A key the pane's bar shows: its letter, its label, what it does in a
 * line (shown on hover and listed by h), and what pressing it runs. `key`
 * names a Button a test or the engine must find again under a label that
 * changes.
 */
type ShownKey = { key?: string; hotkey: string; label: string; about: string; onPress: () => unknown }

const itemsAtom = atom({ plugin: 'ledger-pane', key: 'items' } as const, [])
const topicsAtom = atom({ plugin: 'ledger-pane', key: 'topics' } as const, [])
const sessionsAtom = atom({ plugin: 'ledger-pane', key: 'sessions' } as const, [])
const projectAtom = atom({ plugin: 'ledger-pane', key: 'project' } as const, null)
const currentAtom = atom({ plugin: 'ledger-pane', key: 'current' } as const, null)
const errorAtom = atom({ plugin: 'ledger-pane', key: 'error' } as const, null)
const trackerFailureAtom = atom({ plugin: 'ledger-pane', key: 'trackerFailure' } as const, null)
const pathAtom = atom({ plugin: 'ledger-pane', key: 'path' } as const, null)
const selectedAtom = atom({ plugin: 'ledger-pane', key: 'selected' } as const, null)
const settledAtom = atom({ plugin: 'ledger-pane', key: 'isShowingSettled' } as const, false)
const flatAtom = atom({ plugin: 'ledger-pane', key: 'isFlat' } as const, false)
const helpAtom = atom({ plugin: 'ledger-pane', key: 'isShowingHelp' } as const, false)
const resolvingAtom = atom({ plugin: 'ledger-pane', key: 'resolving' } as const, null)
const promotingAtom = atom({ plugin: 'ledger-pane', key: 'promoting' } as const, null)
const namingAtom = atom({ plugin: 'ledger-pane', key: 'naming' } as const, null)
const pickingAtom = atom({ plugin: 'ledger-pane', key: 'picking' } as const, null)
const mergingAtom = atom({ plugin: 'ledger-pane', key: 'merging' } as const, null)
const clearingAtom = atom({ plugin: 'ledger-pane', key: 'clearing' } as const, null)
const clearingItemAtom = atom({ plugin: 'ledger-pane', key: 'clearingItem' } as const, null)
const detailAtom = atom({ plugin: 'ledger-pane', key: 'detail' } as const, null)
const movingAtom = atom({ plugin: 'ledger-pane', key: 'moving' } as const, null)
const promptOpenAtom = atom({ plugin: 'ledger-pane', key: 'isPromptOpen' } as const, false)

// The tracker beads come from; the only place the hooks name it.
const TRACKER = BEADS

// Set at session start, and again after a reload runs it anew. `dbPath`
// stays null when the database could not be opened, which turns every
// capture off.
let dbPath: string | null = null
// The Claude Code session the current link was made for. A `/clear` goes
// on under a new ID without a session start, so it is compared before each
// capture (`ensureCurrent`).
let sessionId = ''
// The session root the current link was made for. A desktop spare starts
// in a folder of its own and is taken up in a project without a session
// start, and `/cd` moves the root too, so it is compared as the ID is.
let linkedRoot: string | null = null
// Whether a person is at the prompt to answer the topic question: true for
// a session started under one, or once a client that draws has attached.
let isInteractive = false
// Whether the pane lets the terminal's own background show through: the
// `background` option's value at each load, which /ledger-background
// switches until the session ends or the plugin is loaded again.
let isTransparent = false
// Each project's issue prefix, or null where the tracker gave none.
const prefixes = new Map<string, string | null>()

const now = (): string => new Date().toISOString()

/** Runs one script through `sqlite3`, rejecting as {@link Runner} says it does. */
async function runSql($: EngineInterface, sql: string): Promise<string> {
  if (dbPath === null) throw new store.LedgerDbError('the database is not open')
  let ran
  try {
    ran = await $.process.run(['sqlite3', '-bail', '-json', dbPath], {
      stdin: store.PRELUDE + sql,
      timeoutMs: SQLITE_TIMEOUT_MS,
    })
  } catch (error) {
    throw new store.LedgerDbError(`could not run sqlite3: ${String(error)}`)
  }
  if (ran.exitCode !== 0) throw new store.LedgerDbError(ran.stderr.trim() || `sqlite3 exited ${ran.exitCode}`)

  return ran.stdout
}

function runner($: EngineInterface): Runner {
  return sql => runSql($, sql)
}

/** Runs one tracker command through `$.process.run`, as {@link CommandRunner} says. */
async function runCommand(
  $: EngineInterface,
  argv: readonly string[],
  cwd: string,
  env: Readonly<Record<string, string>> | undefined,
): Promise<{ exitCode: number; stdout: string; stderr: string }> {
  const ran = await $.process.run([...argv], { cwd, timeoutMs: BD_TIMEOUT_MS, ...(env === undefined ? {} : { env: { ...env } }) })
  return { exitCode: ran.exitCode, stdout: ran.stdout, stderr: ran.stderr }
}

function commands($: EngineInterface): CommandRunner {
  return (argv, cwd, env) => runCommand($, argv, cwd, env)
}

/**
 * Records a failure where the person can find it: the debug log always,
 * and the pane, which shows the latest one.
 */
async function fail($: EngineInterface, where: string, error: unknown): Promise<void> {
  const message = error instanceof Error ? error.message : String(error)
  $.ui.log(`ledger-pane: ${where}: ${message}`, { to: 'debug' })
  await update($, errorAtom, () => `${where}: ${message}`)
}

/** The ledger as last read, from the state the pane draws from. */
async function ledgerOf($: EngineInterface): Promise<Ledger> {
  return { items: await read($, itemsAtom), topics: await read($, topicsAtom), sessions: await read($, sessionsAtom) }
}

/**
 * Reads every project's items, topics and ledger sessions into the state
 * the pane draws from. A tier shown that no longer exists (cleared,
 * merged, pruned) sends the pane home. False when the database could not
 * be read, which leaves the state as last read: good enough to draw, with
 * the error beside it, but not to answer Claude from.
 */
async function reload($: EngineInterface): Promise<boolean> {
  if (dbPath === null) return false
  try {
    const ledger = await store.load(runner($))
    await update($, itemsAtom, () => ledger.items)
    await update($, topicsAtom, () => ledger.topics)
    await update($, sessionsAtom, () => ledger.sessions)
    const path = await read($, pathAtom)
    if (path !== null && !isLive(ledger, path)) await update($, pathAtom, () => null)
    return true
  } catch (error) {
    await fail($, 'reading the ledger', error)
    return false
  }
}

/**
 * The ledger session this Claude Code session writes to, linked on first
 * use rather than at session start, so a desktop spare that is never taken
 * up leaves nothing behind. It is linked anew when the session's ID has
 * changed since the last link (a `/clear`), when its root has moved (a
 * spare taken up, a `/cd`), or when `isForced` because the old one was
 * cleared or continued away from. The project is the root's repository,
 * else the root itself, and is asked of the repository only when the root
 * has moved. A new ledger session goes under `topic`, null for Unsorted.
 * Null while the ledger cannot be used.
 */
async function ensureCurrent($: EngineInterface, isForced = false, topic: string | null = null): Promise<SessionKey | null> {
  if (dbPath === null) return null
  const id = await $.session.id()
  const root = await $.session.root()
  const current = await read($, currentAtom)
  if (!isForced && id === sessionId && root === linkedRoot && current !== null) return current
  const run = runner($)
  const at = now()
  let project = await read($, projectAtom)
  if (root !== linkedRoot || project === null) {
    const repo = await $.session.repo()
    const found = repo?.root ?? root
    await store.ensureProject(run, found, repo?.remote ?? null, at)
    await update($, projectAtom, () => found)
    project = found
    linkedRoot = root
  }
  sessionId = id
  const session = await store.linkSession(run, { project, claudeSession: id, name: dayLabel(at), topic }, at)
  const key = { project, session }
  await update($, currentAtom, () => key)

  return key
}

/**
 * Opens the database and prunes what has aged out. The session's project
 * and ledger session are left to its first use (`ensureCurrent`): a desktop
 * spare starts in a folder of its own and may never be taken up.
 */
async function start($: EngineInterface, retentionDays: number): Promise<void> {
  sessionId = ''
  linkedRoot = null
  await update($, currentAtom, () => null)
  await update($, projectAtom, () => null)
  const home = await $.env.get('HOME')
  if (home === undefined) {
    await fail($, 'opening the ledger', 'HOME is not set, so there is nowhere to keep the database')
    return
  }
  const folder = `${home}/${DB_FOLDER}`
  try {
    const made = await $.process.run(['mkdir', '-p', folder], { timeoutMs: 5_000 })
    if (made.exitCode !== 0) throw new store.LedgerDbError(made.stderr.trim())
    dbPath = `${folder}/ledger.db`
    const run = runner($)
    await store.open(run)
    await store.prune(run, new Date(Date.now() - retentionDays * DAY_MS).toISOString(), null)
    await update($, errorAtom, () => null)
  } catch (error) {
    dbPath = null
    await fail($, 'opening the ledger', error)
    return
  }
  await reload($)
}

/** The project's issue prefix, asked of the tracker once per project. */
async function prefixOf($: EngineInterface, project: string): Promise<string | null> {
  if (prefixes.has(project)) return prefixes.get(project) ?? null
  const prefix = await TRACKER.prefix(commands($), project)
  prefixes.set(project, prefix)

  return prefix
}

/**
 * What the tracker says now of `ids`, or null when it did not answer. Its
 * failure is shown in the pane, since every bead status the ledger shows
 * may then be stale, and the next answer clears it.
 */
async function statesOf($: EngineInterface, project: string, ids: readonly string[]): Promise<IssueState[] | null> {
  const answer = await TRACKER.states(commands($), project, ids)
  if ('failure' in answer) {
    $.ui.log(`ledger-pane: refreshing beads: ${answer.failure}`, { to: 'debug' })
    await update($, trackerFailureAtom, () => answer.failure)
    return null
  }
  await update($, trackerFailureAtom, () => null)

  return answer.states
}

/**
 * Asks the tracker about every tracked bead of the project and writes what
 * it says. Null when the beads are now fresh, or none is tracked; else why
 * their cached statuses may be stale.
 */
async function refreshTracked($: EngineInterface, project: string): Promise<string | null> {
  try {
    const run = runner($)
    const ids = await store.trackedBeads(run, project)
    if (ids.length === 0) return null
    const shown = await statesOf($, project, ids)
    if (shown === null) return (await read($, trackerFailureAtom)) ?? 'bd did not answer'
    const missing = ids.filter(id => !shown.some(bead => bead.id === id))
    await store.refreshBeads(run, project, shown, missing, now())
    return null
  } catch (error) {
    await fail($, 'refreshing beads', error)
    return error instanceof Error ? error.message : String(error)
  }
}

/**
 * Records what a shell command's tracker calls did: each bead it created
 * is tracked in this session's ledger session, and each tracked bead its
 * output names is refreshed. IDs come from the output, never the command,
 * since `bd` accepts a prefix of one.
 */
async function captureShell($: EngineInterface, isCreating: boolean, stdout: string): Promise<void> {
  const current = await ensureCurrent($)
  if (current === null) return
  const { project } = current
  const run = runner($)
  const prefix = await prefixOf($, project)
  const created = isCreating ? TRACKER.createdIds(stdout, prefix) : []
  const tracked = await store.trackedBeads(run, project)
  const mentioned = prefix === null ? [] : TRACKER.mentionedIds(stdout, prefix).filter(id => tracked.includes(id))
  const asked = [...new Set([...created, ...mentioned])]
  if (asked.length === 0) return
  const shown = await statesOf($, project, asked)
  if (shown === null) return
  for (const id of created) {
    const bead = shown.find(one => one.id === id)
    if (bead !== undefined) await store.trackBead(run, current, bead, sessionId, now())
  }
  await store.refreshBeads(
    run,
    project,
    shown.filter(bead => mentioned.includes(bead.id)),
    mentioned.filter(id => !shown.some(bead => bead.id === id)),
    now(),
  )
  await reload($)
}

/**
 * Acts on the person's answer to the topic question: the ledger session is
 * filed under the topic named, made when the project has none of that
 * name; null leaves it in Unsorted. An archived topic is not attached to.
 */
async function answerTopic($: EngineInterface, current: SessionKey, name: string | null): Promise<void> {
  const run = runner($)
  await store.markTopicAsked(run, current, now())
  if (name === null) return
  const existing = (await read($, topicsAtom)).find(
    topic => topic.project === current.project && topic.name.toLowerCase() === name.toLowerCase(),
  )
  if (existing !== undefined && existing.archivedAt !== null) {
    $.ui.toast(`Topic "${existing.name}" is archived; unarchive it in /ledger to attach this session.`)
    return
  }
  const topic = await store.findOrCreateTopic(run, current.project, name, sessionId, now())
  await store.attachSession(run, current, topic.id, sessionId, now())
}

/**
 * Records each question the dialog put: resolved with the person's answer,
 * or open when they left it unanswered. Claude saw the answers, so these
 * are not told back to it. The topic question is acted on, not recorded.
 */
async function captureQuestions(
  $: EngineInterface,
  questions: readonly { question: string; header?: string; options?: readonly { label: string }[] }[],
  answers: Readonly<Record<string, unknown>> | undefined,
  isIdleTimeout: boolean,
): Promise<void> {
  const current = await ensureCurrent($)
  if (current === null) return
  const named = topicAnswer(questions, answers, isIdleTimeout)
  if (named !== undefined) await answerTopic($, current, named)
  const run = runner($)
  for (const asked of askedQuestions(questions, answers)) {
    await store.openDecision(
      run,
      {
        project: current.project,
        ledgerSession: current.session,
        title: asked.title,
        options: asked.options,
        source: 'question',
        sessionId,
        status: asked.answer === null ? 'open' : 'resolved',
        resolution: asked.answer,
      },
      'agent',
      now(),
    )
  }
  await reload($)
}

/**
 * The project an `edit`, `resolve` or `drop` acts in: the session's own, `here`,
 * when the call names none, else the ledger project `given` names, read
 * from the ledger as it stands so a project first seen by another session
 * since this one last read is found.
 */
async function projectOf(
  $: EngineInterface,
  given: string | null,
  here: string,
): Promise<{ root: string } | { refusal: string }> {
  if (given === null) return { root: here }
  await reload($)
  const roots = [...new Set((await read($, sessionsAtom)).map(session => session.project))]

  return projectNamed(given, roots)
}

/** Serves one call of the `record_decision` tool: its answer, or a refusal. */
async function serveTool(
  $: EngineInterface,
  input: Readonly<Record<string, unknown>>,
): Promise<{ result: string } | { deny: string }> {
  let current: SessionKey | null = null
  try {
    current = await ensureCurrent($)
  } catch (error) {
    await fail($, 'linking the session', error)
  }
  if (current === null) {
    return { deny: `The decision ledger is unavailable: ${(await read($, errorAtom)) ?? 'it has not started'}.` }
  }
  const request = toolRequest(input)
  if ('refusal' in request) return { deny: request.refusal }
  const run = runner($)
  try {
    switch (request.action) {
      case 'open': {
        const id = await store.openDecision(
          run,
          {
            project: current.project,
            ledgerSession: current.session,
            title: request.title,
            options: request.options,
            source: 'tool',
            sessionId,
            status: 'open',
            resolution: null,
          },
          'agent',
          now(),
        )
        await reload($)
        return { result: `Opened ${id}. Resolve it with this id once the person answers.` }
      }
      case 'edit': {
        const project = await projectOf($, request.project, current.project)
        if ('refusal' in project) return { deny: project.refusal }
        const key = { project: project.root, id: request.id }
        const outcome = await store.editDecision(run, key, { title: request.title, options: request.options }, sessionId, now())
        await reload($)
        const where = project.root === current.project ? 'this project' : projectName(project.root)
        switch (outcome) {
          case 'edited':
            return { result: `Edited ${request.id}; it keeps its id.` }
          case 'unchanged':
            return { deny: `That edit leaves ${request.id} as it is.` }
          case 'settled':
            return { deny: `${request.id} is settled; only an open decision can be edited.` }
          case 'missing':
            return { deny: `No decision ${request.id} in ${where}.` }
        }
      }
      case 'resolve':
      case 'drop': {
        const change =
          request.action === 'resolve'
            ? ({ status: 'resolved', resolution: request.resolution } as const)
            : ({ status: 'dropped', resolution: request.reason } as const)
        const action = request.action === 'resolve' ? 'resolved' : 'dropped'
        const project = await projectOf($, request.project, current.project)
        if ('refusal' in project) return { deny: project.refusal }
        const key = { project: project.root, id: request.id }
        const changed = await store.changeDecision(run, key, change, 'agent', action, sessionId, now())
        await reload($)
        const where = project.root === current.project ? 'this project' : projectName(project.root)
        return changed
          ? { result: `${action === 'resolved' ? 'Resolved' : 'Dropped'} ${request.id}.` }
          : { deny: `No decision ${request.id} in ${where}.` }
      }
    }
  } catch (error) {
    await fail($, 'recording a decision', error)
    return { deny: `The decision ledger could not record that: ${error instanceof Error ? error.message : String(error)}` }
  }
}

/**
 * Serves one call of the `query_ledger` tool: its answer, or a refusal.
 * It is answered from the ledger as it stands, so a refusal never waits
 * for `bd`. A list that may hold beads is then answered again once they are
 * refreshed, since `bd` may have changed them outside this session; when
 * that fails the answer comes from the cache and says so.
 */
async function serveQuery(
  $: EngineInterface,
  input: Readonly<Record<string, unknown>>,
): Promise<{ result: string } | { deny: string }> {
  let current: SessionKey | null = null
  try {
    current = await ensureCurrent($)
  } catch (error) {
    await fail($, 'linking the session', error)
  }
  if (current === null) {
    return { deny: `The ledger is unavailable: ${(await read($, errorAtom)) ?? 'it has not started'}.` }
  }
  const query = queryRequest(input)
  if ('refusal' in query) return { deny: query.refusal }
  const unread = async () => ({ deny: `The ledger could not be read: ${(await read($, errorAtom)) ?? 'the database did not answer'}.` })
  if (!(await reload($))) return unread()
  const ledger = await ledgerOf($)
  let answer = 'id' in query ? decisionAnswer(ledger, current, query.id) : queryAnswer(ledger, current, query, null)
  if (!('id' in query) && query.kind !== 'decision' && !('refusal' in answer)) {
    const staleBecause = await refreshTracked($, current.project)
    if (!(await reload($))) return unread()
    answer = queryAnswer(await ledgerOf($), current, query, staleBecause)
  }

  return 'refusal' in answer ? { deny: answer.refusal } : { result: answer.text }
}

/**
 * The context for the person's next prompt: their pane changes since the
 * last one, and, for an interactive session whose ledger session has no
 * topic and has not been asked, the instruction to put the topic question,
 * sent once. The first prompt is also kept, whole, as the ledger
 * session's opening prompt.
 */
async function promptContext($: EngineInterface, prompt: string): Promise<string[]> {
  const current = await ensureCurrent($)
  if (current === null) return []
  const run = runner($)
  const context: string[] = []
  const notes = noteText(await store.takeNotes(run, sessionId))
  if (notes !== null) context.push(notes)
  const own = async () => (await read($, sessionsAtom)).find(one => one.project === current.project && one.id === current.session)
  // A session linked since the last read (after a `/clear`) is read in first.
  const session = (await own()) ?? (await reload($), await own())
  if (session !== undefined && session.firstPrompt === null) await store.keepFirstPrompt(run, current, prompt, now())
  if (isInteractive && session !== undefined && session.topic === null && session.topicAskedAt === null) {
    const ledger = await ledgerOf($)
    context.push(topicInstruction(recentTopics(ledger, current.project).map(topic => topic.name)))
    await store.markTopicAsked(run, current, now())
  }
  await reload($)

  return context
}

/**
 * A prompt the person sent that opens as a pane answer does is a reply they
 * drafted from `Something else…`: it is recorded as their answer to that
 * decision, which stays open for Claude to settle. A plugin's prompt is
 * never taken for one, so an answer the pane sent itself is recorded once,
 * when it was sent.
 */
async function recordDraftedReply($: EngineInterface, prompt: string, origin: PromptOrigin | undefined): Promise<void> {
  if (origin?.kind === 'plugin') return
  const reply = draftedReply(prompt, await read($, itemsAtom))
  if (reply === null) return
  await store.logAnswer(runner($), reply.key, { kind: 'reply', text: reply.text }, sessionId, now())
  await reload($)
}

/** The tier the pane shows: the one navigated to, else the session's home. */
async function shownPath($: EngineInterface): Promise<TierPath> {
  return (await read($, pathAtom)) ?? homePath(await ledgerOf($), await read($, currentAtom))
}

/** Closes every prompt the pane may have open: a resolution, a name, a picker, a confirmation. */
async function closePrompts($: EngineInterface): Promise<void> {
  await update($, resolvingAtom, () => null)
  await update($, promotingAtom, () => null)
  await update($, namingAtom, () => null)
  await update($, pickingAtom, () => null)
  await update($, mergingAtom, () => null)
  await update($, clearingAtom, () => null)
  await update($, clearingItemAtom, () => null)
}

/** Shows another tier, with nothing selected. */
async function navigate($: EngineInterface, path: TierPath): Promise<void> {
  await update($, pathAtom, () => path)
  await update($, selectedAtom, () => null)
  await update($, detailAtom, () => null)
  await update($, promptOpenAtom, () => false)
  await closePrompts($)
}

/** Selects a row, folding away another's detail and closing any prompt. */
async function select($: EngineInterface, key: RowKey): Promise<void> {
  await update($, selectedAtom, () => key)
  await update($, detailAtom, () => null)
  await closePrompts($)
}

/**
 * The focus ring moved onto an element of the pane: a row it lands on is
 * selected, so the keys act on the row the ring is on. Were they apart, a
 * key pressed with the ring on an unselected row would find no button of
 * the pane's to press, and the pane would give up the keyboard.
 */
async function focusRow($: EngineInterface, element: string | undefined): Promise<void> {
  if (element === undefined || !element.startsWith('{')) return
  let key: RowKey
  try {
    key = JSON.parse(element) as RowKey
  } catch {
    return
  }
  if (!['project', 'topic', 'session', 'item'].includes(key.row)) return
  if (!isSameRow(await read($, selectedAtom), key)) await select($, key)
}

/**
 * A row was pressed: one not yet selected (by a click) is selected; the
 * selected row, which the focus ring's row is, drills into the tier it
 * names or expands its item.
 */
async function press($: EngineInterface, key: RowKey): Promise<void> {
  if (!isSameRow(await read($, selectedAtom), key)) {
    await select($, key)
    return
  }
  const path = pathOf(key)
  if (path !== null) await navigate($, path)
  else if (key.row === 'item') await toggleDetail($, { project: key.project, id: key.id })
}

/**
 * Expands an item's detail beneath its row, or collapses it when it is
 * expanded. A bead's text is asked of the tracker on each expand and kept
 * only while expanded; a decision's is drawn from the ledger.
 */
async function toggleDetail($: EngineInterface, key: ItemKey): Promise<void> {
  const shown = await read($, detailAtom)
  if (shown !== null && shown.key.project === key.project && shown.key.id === key.id) {
    await update($, detailAtom, () => null)
    return
  }
  const item = (await read($, itemsAtom)).find(one => one.project === key.project && one.id === key.id)
  if (item === undefined) return
  await update($, detailAtom, () => ({ key, text: null, isFailed: false }))
  if (item.kind !== 'bead') return
  const fetched = await TRACKER.detail(commands($), item.project, item.id)
  await update($, detailAtom, open =>
    open === null || open.key.project !== key.project || open.key.id !== key.id
      ? open
      : 'text' in fetched
        ? { key, text: fetched.text, isFailed: false }
        : { key, text: fetched.failure, isFailed: true },
  )
}

/** An open decision of the ledger as it stands, or undefined when it is gone or settled. */
async function openDecision($: EngineInterface, key: ItemKey): Promise<DecisionItem | undefined> {
  const item = (await read($, itemsAtom)).find(one => one.project === key.project && one.id === key.id)
  return item?.kind === 'decision' && item.status === 'open' ? item : undefined
}

/**
 * An option row was pressed: the option goes to Claude as the person's
 * answer, a prompt of its own once the session is idle, and the decision
 * stays open for Claude to settle. The prompt reads as the person's own
 * words (`asUser`), since they chose it. This plugin's own `prompt.submit`
 * hook does not hear what it submits, so no pane changes ride along; they
 * wait for the person's next prompt.
 *
 * The submission resolves only as the prompt enters, which waits out a
 * running turn, so the press does not wait on it (the row's `onPress`
 * drops the promise) and a toast says the answer is on its way. The answer
 * is recorded once the prompt has entered, never for one a hook dropped.
 */
async function answerWith($: EngineInterface, key: ItemKey, option: string): Promise<void> {
  const item = await openDecision($, key)
  if (item === undefined) return
  const text = answerText(item, answerPlace(item, await read($, sessionsAtom), await read($, topicsAtom)), option)
  $.ui.toast(`Sending ${item.id}'s answer to Claude.`)
  try {
    const sent = await $.prompt.submit({ text, asUser: true })
    if (sent.drop !== undefined) {
      $.ui.toast(`${item.id}'s answer was not sent: ${sent.drop}`)
      return
    }
  } catch (error) {
    await fail($, 'sending the answer to Claude', error)
    return
  }
  try {
    await store.logAnswer(runner($), key, { kind: 'option', option }, sessionId, now())
  } catch (error) {
    await fail($, 'recording the answer', error)
  }
  await reload($)
}

/**
 * `Something else…` was pressed: the answer's opening and question go in
 * the prompt box with the answer left empty, for the person to write their
 * own answer or start a conversation about the decision. Nothing is
 * recorded until they send it (the `prompt.submit` hook); a draft never
 * sent leaves nothing. A draft already in the box is kept, the reply put
 * after it.
 */
async function draftReply($: EngineInterface, key: ItemKey): Promise<void> {
  const item = await openDecision($, key)
  if (item === undefined) return
  const text = answerText(item, answerPlace(item, await read($, sessionsAtom), await read($, topicsAtom)), null)
  const draft = await $.prompt.read()
  const filled = await $.prompt.fill(draft.text.trim() === '' ? { text } : { text: `\n${text}`, mode: 'append' })
  if (!filled.isFilled) {
    $.ui.toast(
      filled.refusal === 'dialog'
        ? 'Close the open dialog, then press Something else… again.'
        : 'There is no prompt box here to write a reply in.',
    )
  }
}

/** u: shows the tier above. */
async function goUp($: EngineInterface): Promise<void> {
  const parent = parentPath(await ledgerOf($), await shownPath($))
  if (parent !== null) await navigate($, parent)
}

/** The selected item, if an item row is selected and still in the list. */
async function selectedItem($: EngineInterface): Promise<Item | undefined> {
  const selected = await read($, selectedAtom)
  if (selected?.row !== 'item') return undefined
  return (await read($, itemsAtom)).find(item => item.project === selected.project && item.id === selected.id)
}

/** Changes the selected decision's standing on the person's behalf, to be told to Claude. */
async function changeSelected(
  $: EngineInterface,
  item: DecisionItem,
  change: store.DecisionChange,
  action: store.Action,
): Promise<void> {
  try {
    await store.changeDecision(runner($), item, change, 'person', action, sessionId, now())
  } catch (error) {
    await fail($, 'changing a decision', error)
  }
  await reload($)
}

/** r: asks for the selected open decision's resolution. */
async function askResolution($: EngineInterface): Promise<void> {
  const item = await selectedItem($)
  if (item?.kind !== 'decision' || item.status !== 'open') {
    $.ui.toast('Select an open decision to resolve.')
    return
  }
  await closePrompts($)
  await update($, resolvingAtom, () => ({ project: item.project, id: item.id }))
}

async function submitResolution($: EngineInterface, key: ItemKey, text: string): Promise<void> {
  await update($, resolvingAtom, () => null)
  const item = (await read($, itemsAtom)).find(one => one.project === key.project && one.id === key.id)
  if (item?.kind !== 'decision') return
  await changeSelected($, item, { status: 'resolved', resolution: text.trim() === '' ? null : text.trim() }, 'resolved')
}

/** d: drops the selected open decision, or stops tracking the selected bead. */
async function dropSelected($: EngineInterface): Promise<void> {
  const item = await selectedItem($)
  if (item === undefined) return
  if (item.kind === 'decision') {
    if (item.status !== 'open') {
      $.ui.toast('Only an open decision can be dropped; o reopens this one.')
      return
    }
    await changeSelected($, item, { status: 'dropped', resolution: null }, 'dropped')
    return
  }
  try {
    await store.untrack(runner($), item, item.title, sessionId, now())
  } catch (error) {
    await fail($, 'untracking a bead', error)
  }
  await update($, selectedAtom, () => null)
  await reload($)
}

/** o: reopens the selected settled decision. */
async function reopenSelected($: EngineInterface): Promise<void> {
  const item = await selectedItem($)
  if (item?.kind !== 'decision' || item.status === 'open') {
    $.ui.toast('Select a resolved or dropped decision to reopen.')
    return
  }
  await changeSelected($, item, { status: 'open', resolution: null }, 'reopened')
}

/** p: asks to promote the selected decision to a bead. */
async function askPromotion($: EngineInterface): Promise<void> {
  const item = await selectedItem($)
  if (item?.kind !== 'decision') {
    $.ui.toast('Select a decision to promote.')
    return
  }
  if (item.promotedTo !== null) {
    $.ui.toast(`${item.id} is already promoted to ${item.promotedTo}.`)
    return
  }
  await closePrompts($)
  await update($, promotingAtom, () => ({ project: item.project, id: item.id }))
}

/**
 * y: creates a decision bead in the decision's own project, tracks it in
 * the decision's ledger session, and links the decision to it.
 */
async function promote($: EngineInterface, key: ItemKey): Promise<void> {
  await update($, promotingAtom, () => null)
  const item = (await read($, itemsAtom)).find(one => one.project === key.project && one.id === key.id)
  if (item?.kind !== 'decision') return
  const created = await TRACKER.createDecision(commands($), item.project, item.title, promotionDescription(item))
  if ('failure' in created) {
    $.ui.toast(created.failure)
    return
  }
  const { id } = created
  try {
    const run = runner($)
    const where = { project: item.project, session: item.ledgerSession }
    await store.trackBead(run, where, { id, title: item.title, status: 'open' }, sessionId, now())
    await store.changeDecision(run, item, { status: item.status, resolution: item.resolution, promotedTo: id }, 'person', 'promoted', sessionId, now())
    $.ui.toast(`Promoted ${item.id} to ${id}.`)
  } catch (error) {
    await fail($, 'recording a promotion', error)
  }
  await reload($)
}

/** n: asks for a new topic's name, in the project shown. */
async function askNewTopic($: EngineInterface): Promise<void> {
  const path = await shownPath($)
  if (path.tier === 'all') {
    $.ui.toast('Open a project to make a topic in it.')
    return
  }
  await closePrompts($)
  await update($, namingAtom, () => ({ purpose: 'new-topic', project: path.project }))
}

/** e: asks for the selected topic's or ledger session's new name. */
async function askRename($: EngineInterface): Promise<void> {
  const selected = await read($, selectedAtom)
  let naming: Naming | null = null
  if (selected?.row === 'topic' && selected.topic !== null) {
    naming = { purpose: 'rename-topic', project: selected.project, topic: selected.topic }
  } else if (selected?.row === 'session') {
    naming = { purpose: 'rename-session', project: selected.project, session: selected.session }
  }
  if (naming === null) {
    $.ui.toast('Select a topic or a session to rename.')
    return
  }
  await closePrompts($)
  await update($, namingAtom, () => naming)
}

/** Whether a topic of the project other than `except` already has `name`, compared without regard to case. */
async function isNameTaken($: EngineInterface, project: string, name: string, except: string | null): Promise<boolean> {
  return (await read($, topicsAtom)).some(
    topic => topic.project === project && topic.id !== except && topic.name.toLowerCase() === name.toLowerCase(),
  )
}

/** Acts on a name typed in the pane: a new topic, or a rename. An empty name changes nothing. */
async function submitName($: EngineInterface, naming: Naming, text: string): Promise<void> {
  await update($, namingAtom, () => null)
  const name = text.trim()
  if (name === '') return
  const run = runner($)
  try {
    switch (naming.purpose) {
      case 'new-topic':
        if (await isNameTaken($, naming.project, name, null)) {
          $.ui.toast(`A topic named "${name}" already exists.`)
          return
        }
        await store.findOrCreateTopic(run, naming.project, name, sessionId, now())
        break
      case 'rename-topic':
        if (!(await store.renameTopic(run, { project: naming.project, topic: naming.topic }, name, sessionId, now()))) {
          $.ui.toast(`A topic named "${name}" already exists.`)
        }
        break
      case 'rename-session':
        await store.renameSession(run, { project: naming.project, session: naming.session }, name, sessionId, now())
        break
    }
  } catch (error) {
    await fail($, 'naming', error)
  }
  await reload($)
}

/**
 * The ledger session t files: the selected session row, else the session
 * whose items are shown; null elsewhere, so t never reaches a session the
 * person is not looking at.
 */
const topicTarget = (selected: RowKey | null, path: TierPath): SessionKey | null =>
  selected?.row === 'session'
    ? { project: selected.project, session: selected.session }
    : path.tier === 'session'
      ? { project: path.project, session: path.session }
      : null

/** t: opens the topic picker for the session {@link topicTarget} names. */
async function askTopic($: EngineInterface): Promise<void> {
  const target = topicTarget(await read($, selectedAtom), await shownPath($))
  if (target === null) {
    $.ui.toast('Select a session to add it to a topic.')
    return
  }
  await closePrompts($)
  await update($, pickingAtom, () => target)
}

/** Files a ledger session under a topic picked, or Unsorted for null. */
async function pickTopic($: EngineInterface, key: SessionKey, topic: string | null): Promise<void> {
  await update($, pickingAtom, () => null)
  try {
    await store.attachSession(runner($), key, topic, sessionId, now())
  } catch (error) {
    await fail($, 'attaching a session', error)
  }
  await reload($)
}

/** Files a ledger session under a topic typed by name, made when the project has none of that name. */
async function pickNewTopic($: EngineInterface, key: SessionKey, text: string): Promise<void> {
  const name = text.trim()
  if (name === '') return
  const existing = (await read($, topicsAtom)).find(
    topic => topic.project === key.project && topic.name.toLowerCase() === name.toLowerCase(),
  )
  if (existing !== undefined && existing.archivedAt !== null) {
    $.ui.toast(`Topic "${existing.name}" is archived; unarchive it first.`)
    return
  }
  try {
    const topic = await store.findOrCreateTopic(runner($), key.project, name, sessionId, now())
    await pickTopic($, key, topic.id)
  } catch (error) {
    await fail($, 'making a topic', error)
  }
}

/** m: opens the merge picker for the selected topic. */
/**
 * m on an item: holds it, to be moved into wherever m is pressed next. The
 * hold outlasts navigation, which is how the target is reached.
 */
async function holdItem($: EngineInterface): Promise<void> {
  const selected = await read($, selectedAtom)
  if (selected?.row !== 'item') return
  await closePrompts($)
  await update($, movingAtom, () => ({ project: selected.project, id: selected.id }))
}

/**
 * m while an item is held: moves it into the session picked, or into a new
 * session made for it under the topic picked, named after the item.
 */
async function moveHeld($: EngineInterface, held: ItemKey, target: MoveTarget): Promise<void> {
  await update($, movingAtom, () => null)
  try {
    const run = runner($)
    if (target.into === 'session') {
      await store.moveItem(run, held, { project: held.project, session: target.session }, sessionId, now())
    } else {
      const item = (await read($, itemsAtom)).find(one => one.project === held.project && one.id === held.id)
      if (item !== undefined) {
        const at = now()
        await store.moveItemToNewSession(run, held, target.topic, namedAfter(at, item.title), sessionId, at)
      }
    }
  } catch (error) {
    await fail($, 'moving an item', error)
  }
  await reload($)
}

async function askMerge($: EngineInterface): Promise<void> {
  const selected = await read($, selectedAtom)
  if (selected?.row !== 'topic' || selected.topic === null) {
    $.ui.toast('Select a topic to merge into another.')
    return
  }
  const source = { project: selected.project, topic: selected.topic }
  await closePrompts($)
  await update($, mergingAtom, () => source)
}

async function mergeInto($: EngineInterface, source: TopicKey, target: string): Promise<void> {
  await update($, mergingAtom, () => null)
  try {
    await store.mergeTopic(runner($), source, target, sessionId, now())
  } catch (error) {
    await fail($, 'merging topics', error)
  }
  await update($, selectedAtom, () => null)
  await reload($)
}

/** z: archives the selected topic, or makes an archived one active again. */
async function toggleArchive($: EngineInterface): Promise<void> {
  const selected = await read($, selectedAtom)
  const topic =
    selected?.row === 'topic'
      ? (await read($, topicsAtom)).find(one => one.project === selected.project && one.id === selected.topic)
      : undefined
  if (topic === undefined) {
    $.ui.toast('Select a topic to archive.')
    return
  }
  try {
    await store.archiveTopic(runner($), { project: topic.project, topic: topic.id }, topic.archivedAt === null, sessionId, now())
  } catch (error) {
    await fail($, 'archiving a topic', error)
  }
  await reload($)
}

/**
 * c: makes this Claude Code session continue the selected earlier ledger
 * session of its project: what it captured so far moves there, and
 * captures write there from now on.
 */
async function continueSelected($: EngineInterface): Promise<void> {
  const selected = await read($, selectedAtom)
  const current = await read($, currentAtom)
  if (selected?.row !== 'session' || current === null || selected.project !== current.project || selected.session === current.session) {
    $.ui.toast('Select an earlier session of this project to continue it.')
    return
  }
  try {
    await store.continueSession(runner($), current.project, current.session, selected.session, sessionId, now())
    await update($, currentAtom, () => ({ project: current.project, session: selected.session }))
  } catch (error) {
    await fail($, 'continuing a session', error)
  }
  await reload($)
}

/** k: asks to clear the selected project, topic or ledger session. */
async function askClear($: EngineInterface): Promise<void> {
  const selected = await read($, selectedAtom)
  if (selected?.row === 'item') {
    const item = await selectedItem($)
    if (item === undefined || isOutstanding(item)) {
      $.ui.toast('Only a settled item can be cleared; d drops or untracks an open one.')
      return
    }
    await closePrompts($)
    await update($, clearingItemAtom, () => ({ project: item.project, id: item.id }))
    return
  }
  let target: ClearTarget | null = null
  if (selected?.row === 'project') target = { tier: 'project', project: selected.project }
  if (selected?.row === 'topic' && selected.topic !== null) target = { tier: 'topic', project: selected.project, topic: selected.topic }
  if (selected?.row === 'session') target = { tier: 'session', project: selected.project, session: selected.session }
  if (target === null) {
    $.ui.toast('Select a project, a topic or a session to clear.')
    return
  }
  await closePrompts($)
  await update($, clearingAtom, () => target)
}

/** y: clears the settled item asked about from the ledger; its bead, if any, is untouched. */
async function clearOneItem($: EngineInterface, key: ItemKey): Promise<void> {
  await update($, clearingItemAtom, () => null)
  try {
    await store.clearItem(runner($), key, sessionId, now())
  } catch (error) {
    await fail($, 'clearing an item', error)
  }
  await update($, selectedAtom, () => null)
  await update($, detailAtom, () => null)
  await reload($)
}

/**
 * y: clears the tier asked about. When the tier held this session's own
 * ledger session, a new one is linked so capture goes on: in the same
 * topic for a cleared session, in Unsorted for a cleared topic or project.
 */
async function clear($: EngineInterface, target: ClearTarget): Promise<void> {
  await update($, clearingAtom, () => null)
  const ledger = await ledgerOf($)
  const current = await read($, currentAtom)
  const own = ledger.sessions.find(session => current !== null && session.project === current.project && session.id === current.session)
  const isOwnGone =
    own !== undefined &&
    own.project === target.project &&
    (target.tier === 'project' ||
      (target.tier === 'topic' && own.topic === target.topic) ||
      (target.tier === 'session' && own.id === target.session))
  try {
    const run = runner($)
    await store.clearTier(run, target, clearSummary(ledger, target).name, sessionId, now())
    if (target.tier === 'project') {
      const repo = await $.session.repo()
      if (current?.project === target.project) await store.ensureProject(run, target.project, repo?.remote ?? null, now())
    }
    if (isOwnGone) await ensureCurrent($, true, target.tier === 'session' ? (own?.topic ?? null) : null)
  } catch (error) {
    await fail($, 'clearing', error)
  }
  await update($, selectedAtom, () => null)
  await reload($)
}

/** What `$.ui.open` is given for the pane's background: nothing for opaque, which leaves the surface's own. */
function background(): { backgroundColor?: 'transparent' } {
  return isTransparent ? { backgroundColor: 'transparent' } : {}
}

async function isPaneOpen($: EngineInterface): Promise<boolean> {
  return (await $.ui.panes()).some(pane => pane.id === PANE)
}

/** Gives an open pane the background now chosen: opening an open pane again only changes how it is drawn. */
async function repaintPane($: EngineInterface): Promise<void> {
  if (await isPaneOpen($)) await $.ui.open({ id: PANE, title: 'Ledger', ...background() })
}

/** /ledger-background: switches the pane between opaque and transparent for this session, open or not. */
async function toggleBackground($: EngineInterface): Promise<string> {
  isTransparent = !isTransparent
  await repaintPane($)

  return `Ledger background: ${isTransparent ? 'transparent' : 'opaque'} for this session.`
}

/** /ledger: opens the pane, or closes it when it is open. */
async function togglePane($: EngineInterface): Promise<string> {
  if (await isPaneOpen($)) {
    await $.ui.close({ id: PANE })
    return 'Ledger closed.'
  }
  // Opening the pane is a use: it links the session, so the pane opens on
  // the session's own topic.
  let current: SessionKey | null = null
  try {
    current = await ensureCurrent($)
  } catch (error) {
    await fail($, 'linking the session', error)
  }
  if (current !== null) await refreshTracked($, current.project)
  await reload($)
  await $.ui.open({ id: PANE, title: 'Ledger', focus: true, ...background() })

  return 'Ledger opened.'
}

export const register: Register = (on, options) => {
  const retentionDays = typeof options.retention_days === 'number' && options.retention_days > 0 ? options.retention_days : 30
  isTransparent = options.background === 'transparent'

  on('session.start', async ($, e, next) => {
    isInteractive = e.isInteractive
    await $.command.register({ name: 'ledger', description: 'Show or hide the ledger of decisions and beads, by project, topic and session' })
    await $.command.register({ name: 'ledger-background', description: 'Switch the ledger pane between an opaque and a transparent background for this session' })
    await $.tool.register({
      name: TOOL,
      description:
        'Records a decision the person is asked to make, so it is tracked in their ledger pane: open it before ' +
        'asking, edit its title or options while it is open, resolve or drop it once they answer. ' +
        'Not for AskUserQuestion questions, which are recorded on their own.',
      inputSchema: TOOL_SCHEMA,
      isDeferred: false,
    })
    await $.tool.register({
      name: QUERY_TOOL,
      description:
        "Lists what the person's decision ledger holds: the beads and decisions captured in this session's topic, " +
        'another topic, this session or the whole project, by status, as IDs and titles. Give a decision\'s id ' +
        'alone to read it in full; open a bead with bd show. Read-only. Beads it did not capture, and ' +
        'closed items since pruned or cleared, are not listed; bd has every bead.',
      inputSchema: QUERY_SCHEMA,
      isDeferred: false,
    })
    await start($, retentionDays)
    // A change to the options loads the plugin again under an open pane.
    await repaintPane($)

    return next(e)
  })

  // A desktop spare starts with no one at it and nothing attached; a person
  // arrives as a client that draws attaches, by when the session's root is
  // already the project they opened it in. The link follows the root at the
  // session's next use, and the topic question is put on the next prompt.
  on('session.attach', async ($, e, next) => {
    isInteractive = true

    return next(e)
  })

  on('command.run', { command: 'ledger' }, async $ => ({ text: await togglePane($) }))

  on('command.run', { command: 'ledger-background' }, async $ => ({ text: await toggleBackground($) }))

  on('turn.complete', async ($, e, next) => {
    // Picks up what parallel sessions in this project recorded meanwhile.
    await reload($)

    return next(e)
  })

  on('prompt.compose', async ($, e, next) => {
    const composed = await next(e)
    if (dbPath === null || !e.tools.includes(TOOL_NAME)) return composed

    return { sections: [...composed.sections, { id: SECTION_ID, text: PROMPT_SECTION, scope: 'session' }] }
  })

  on('prompt.submit', async ($, e, next) => {
    if (dbPath === null) return next(e)
    let context: string[] = []
    try {
      context = await promptContext($, e.text)
    } catch (error) {
      await fail($, 'preparing the prompt’s context', error)
    }
    try {
      await recordDraftedReply($, e.text, e.origin)
    } catch (error) {
      await fail($, 'recording a reply to a decision', error)
    }

    return next(context.length === 0 ? e : { ...e, context: [...(e.context ?? []), ...context] })
  })

  on('tool.call', { tool: 'Bash' }, async ($, e, next) => {
    const result = await next(e)
    if (e.tool !== 'Bash' || dbPath === null || 'deny' in result) return result
    const effect = TRACKER.effectOf(e.command)
    if (!effect.isChanging) return result
    try {
      await captureShell($, effect.isCreating, (result.result as { stdout?: string }).stdout ?? '')
    } catch (error) {
      await fail($, 'recording beads', error)
    }

    return result
  })

  on('tool.call', { tool: 'AskUserQuestion' }, async ($, e, next) => {
    const result = await next(e)
    if (e.tool !== 'AskUserQuestion' || dbPath === null) return result
    const answered = 'deny' in result ? undefined : (result.result as { answers?: Readonly<Record<string, unknown>>; afkTimeoutMs?: number })
    try {
      await captureQuestions($, e.questions, answered?.answers, answered?.afkTimeoutMs !== undefined)
    } catch (error) {
      await fail($, 'recording questions', error)
    }

    return result
  })

  // The matcher takes built-in names or a pattern; a registered tool is matched by pattern.
  on('tool.call', { tool: TOOL_PATTERN }, async ($, e) => serveTool($, e as unknown as Readonly<Record<string, unknown>>))

  on('tool.call', { tool: QUERY_TOOL_PATTERN }, async ($, e) => serveQuery($, e as unknown as Readonly<Record<string, unknown>>))

  on('ui.focus', { requestId: PANE }, async ($, e, next) => {
    const result = await next(e)
    if (result.deny === undefined) await focusRow($, e.element)

    return result
  })

  on('ui.render', { component: 'Pane', requestId: PANE }, async ($, e) => {
    const elements = $.ui.resolve(e)
    const { Box, Button, Text } = elements
    // Mobile has no text field: a resolution is then recorded without
    // words, a topic is picked from those there are, and naming is off.
    const Input = 'Input' in elements ? elements.Input : undefined
    const ledger: Ledger = { items: await read($, itemsAtom), topics: await read($, topicsAtom), sessions: await read($, sessionsAtom) }
    const current = await read($, currentAtom)
    const error = await read($, errorAtom)
    const trackerFailure = await read($, trackerFailureAtom)
    const selected = await read($, selectedAtom)
    const isShowingSettled = await read($, settledAtom)
    const isFlat = await read($, flatAtom)
    const isShowingHelp = await read($, helpAtom)
    const resolving = await read($, resolvingAtom)
    const promoting = await read($, promotingAtom)
    const naming = await read($, namingAtom)
    const picking = await read($, pickingAtom)
    const merging = await read($, mergingAtom)
    const clearing = await read($, clearingAtom)
    const clearingItem = await read($, clearingItemAtom)
    const detail = await read($, detailAtom)
    const moving = await read($, movingAtom)
    const isPromptOpen = await read($, promptOpenAtom)
    const path = (await read($, pathAtom)) ?? homePath(ledger, current)
    const width = Math.max(10, e.props.bodyColumns - BUTTON_CHROME)
    const canFlatten = path.tier === 'all' || path.tier === 'project'
    const lines = tierView(ledger, path, { current, isShowingSettled, isFlat: isFlat && canFlatten })
    const indent = path.tier === 'session' ? '' : '  '
    const chosenItem = selected?.row === 'item' ? ledger.items.find(item => item.project === selected.project && item.id === selected.id) : undefined
    const mark = (key: RowKey): string => (isSameRow(selected, key) ? '▸' : ' ')

    const shownItems =
      path.tier === 'all'
        ? ledger.items
        : path.tier === 'project'
          ? ledger.items.filter(item => item.project === path.project)
          : lines.flatMap(line => (line.line === 'item' ? [line.item] : []))
    const counts = countsOf(shownItems)
    // A session's opening prompt, collapsed to the start of its first line
    // until opened: whole, it can run to pages.
    const opening =
      path.tier === 'session'
        ? ledger.sessions.find(one => one.project === path.project && one.id === path.session)?.firstPrompt || null
        : null
    // Each tier above the one shown is a button that goes straight there;
    // the tier shown, last, is only text. A crumb's key is not a row's
    // JSON, so the focus ring landing on it selects no row (`focusRow`).
    const crumbs = breadcrumb(ledger, path)
    const header = (
      <Box flexDirection="column">
        <Box key="breadcrumb" flexWrap="wrap">
          <Text bold>Ledger · </Text>
          {crumbs.map((crumb, at) =>
            at === crumbs.length - 1 ? (
              <Text key={`crumb-${crumb.path.tier}`} bold>
                {crumb.label}
              </Text>
            ) : (
              <Box key={`crumb-row-${crumb.path.tier}`}>
                <Button plain key={`crumb-${crumb.path.tier}`} onPress={() => navigate($, crumb.path)}>
                  <Text bold>{crumb.label}</Text>
                </Button>
                <Text bold> › </Text>
              </Box>
            ),
          )}
        </Box>
        <Text dimColor>
          {counts.decisions} open decision{counts.decisions === 1 ? '' : 's'} · {counts.beads} bead
          {counts.beads === 1 ? '' : 's'}
        </Text>
        {opening !== null && (
          <Button
            plain
            key="opened-with"
            label={isPromptOpen ? '▾ Opened with:' : `▸ Opened with: ${clip(opening.replace(/\s+/g, ' ').trim(), width - 16)}`}
            onPress={() => update($, promptOpenAtom, isOn => !isOn)}
          />
        )}
        {opening !== null &&
          isPromptOpen &&
          wrapDetail(opening, width - 2).map((part, at) => (
            <Text key={`p${at}`} dimColor>
              {'  '}
              {part}
            </Text>
          ))}
      </Box>
    )

    const topicRow = selected?.row === 'topic' && selected.topic !== null
    const sessionRow = selected?.row === 'session'
    const sessionOf = (key: SessionKey | null) =>
      key === null ? undefined : ledger.sessions.find(session => session.project === key.project && session.id === key.session)
    const filed = sessionOf(topicTarget(selected, path))
    const pickedTopic = sessionOf(picking)?.topic ?? null
    const heldItem = moving === null ? undefined : ledger.items.find(item => item.project === moving.project && item.id === moving.id)
    const target = moving === null || heldItem === undefined ? null : moveTarget(ledger, moving, selected, path)
    const chosenTopic = topicRow ? ledger.topics.find(topic => topic.project === selected.project && topic.id === selected.topic) : undefined
    const isSettledChosen = chosenItem !== undefined && !isOutstanding(chosenItem)
    const clearedTier = selected?.row === 'project' ? 'project' : topicRow ? 'topic' : sessionRow ? 'session' : null
    // Each key the selection and tier allow, with what it does: the bar
    // shows the label, hovering a key shows its line, and h lists them all.
    const shownKeys: ShownKey[] = [
      ...(chosenItem?.kind === 'decision' && chosenItem.status === 'open'
        ? [{ hotkey: 'r', label: 'resolve', about: 'settles this decision with the answer you type, or none', onPress: () => askResolution($) }]
        : []),
      ...(chosenItem !== undefined && isOutstanding(chosenItem)
        ? [
            chosenItem.kind === 'bead'
              ? { hotkey: 'd', label: 'untrack', about: 'stops listing this bead in the ledger; the bead in bd is untouched', onPress: () => dropSelected($) }
              : { hotkey: 'd', label: 'drop', about: 'settles this decision as no longer needing an answer; o reopens it', onPress: () => dropSelected($) },
          ]
        : []),
      ...(chosenItem?.kind === 'decision' && chosenItem.status !== 'open'
        ? [{ hotkey: 'o', label: 'reopen', about: 'makes this settled decision open again', onPress: () => reopenSelected($) }]
        : []),
      ...(chosenItem?.kind === 'decision' && chosenItem.promotedTo === null
        ? [{ hotkey: 'p', label: 'promote', about: "creates a bd decision bead holding this decision's options and answer, after a y", onPress: () => askPromotion($) }]
        : []),
      ...(path.tier === 'project' && Input !== undefined
        ? [{ hotkey: 'n', label: 'new topic', about: 'makes a topic in this project to group sessions; t on a session adds it', onPress: () => askNewTopic($) }]
        : []),
      ...(filed !== undefined
        ? [
            filed.topic === null
              ? { hotkey: 't', label: 'add to topic', about: 'files this session and its items under a topic, or a new one you name', onPress: () => askTopic($) }
              : { hotkey: 't', label: 'move to topic', about: 'moves this session and its items to another topic, a new one, or Unsorted', onPress: () => askTopic($) },
          ]
        : []),
      ...((topicRow || sessionRow) && Input !== undefined
        ? [{ hotkey: 'e', label: 'rename', about: `renames this ${topicRow ? 'topic' : 'session'}`, onPress: () => askRename($) }]
        : []),
      ...(heldItem === undefined && chosenItem !== undefined
        ? [{ hotkey: 'm', label: 'move', about: 'holds this item to move it: then m on another session or topic puts it there; x lets it go', onPress: () => holdItem($) }]
        : []),
      ...(heldItem === undefined && topicRow
        ? [{ hotkey: 'm', label: 'merge', about: 'moves every session of this topic into another topic, then deletes this one', onPress: () => askMerge($) }]
        : []),
      ...(moving !== null && target !== null
        ? [
            target.into === 'session'
              ? { key: 'move-here', hotkey: 'm', label: 'move here', about: 'puts the held item in this session', onPress: () => moveHeld($, moving, target) }
              : {
                  key: 'move-here',
                  hotkey: 'm',
                  label: 'move to a new session',
                  about: 'puts the held item in a new session made here, named after it',
                  onPress: () => moveHeld($, moving, target),
                },
          ]
        : []),
      ...(chosenTopic !== undefined
        ? [
            chosenTopic.archivedAt === null
              ? { hotkey: 'z', label: 'archive', about: 'hides this topic from the project and the topic question; its sessions are kept', onPress: () => toggleArchive($) }
              : { hotkey: 'z', label: 'unarchive', about: 'shows this topic again and offers it in the topic question', onPress: () => toggleArchive($) },
          ]
        : []),
      ...(sessionRow && current !== null && selected.session !== current.session && selected.project === current.project
        ? [{ hotkey: 'c', label: 'continue here', about: 'makes this Claude Code session write to this earlier session from now on', onPress: () => continueSelected($) }]
        : []),
      ...(clearedTier !== null
        ? [{ hotkey: 'k', label: 'clear', about: `deletes this ${clearedTier} and everything in it from the ledger, after a y; beads in bd are untouched`, onPress: () => askClear($) }]
        : isSettledChosen
          ? [{ hotkey: 'k', label: 'clear', about: 'deletes this settled item from the ledger, after a y; a bead in bd is untouched', onPress: () => askClear($) }]
          : []),
      isShowingSettled
        ? { hotkey: 's', label: 'hide done', about: 'hides settled items, finished sessions, archived topics and quiet projects again', onPress: () => update($, settledAtom, isOn => !isOn) }
        : { hotkey: 's', label: 'show done', about: 'shows settled items, finished sessions, archived topics and quiet projects', onPress: () => update($, settledAtom, isOn => !isOn) },
      ...(canFlatten
        ? [
            isFlat
              ? { hotkey: 'i', label: 'tiers', about: 'goes back to the tiers beneath this one', onPress: () => update($, flatAtom, isOn => !isOn) }
              : { hotkey: 'i', label: 'items', about: 'lists every outstanding item beneath this tier, without its tiers', onPress: () => update($, flatAtom, isOn => !isOn) },
          ]
        : []),
      ...(path.tier !== 'all' ? [{ hotkey: 'u', label: 'up', about: 'goes up one tier', onPress: () => goUp($) }] : []),
      isShowingHelp
        ? { hotkey: 'h', label: 'hide help', about: 'hides the list of what each key does', onPress: () => update($, helpAtom, isOn => !isOn) }
        : { hotkey: 'h', label: 'help', about: 'lists what each key shown does', onPress: () => update($, helpAtom, isOn => !isOn) },
    ]
    const keys = (
      <Box flexDirection="column">
        <Box flexWrap="wrap" columnGap={2}>
          {shownKeys.map(shown => (
            <Box key={`key-${shown.hotkey}`} hover={{ scope: `about-${shown.hotkey}` }}>
              <Button plain key={shown.key} hotkey={shown.hotkey} label={shown.label} onPress={shown.onPress} />
            </Box>
          ))}
        </Box>
        {isShowingHelp
          ? shownKeys.map(shown => (
              <Box key={`help-${shown.hotkey}`}>
                <Text dimColor>
                  {shown.hotkey} {shown.label}: {shown.about}
                </Text>
              </Box>
            ))
          : shownKeys.map(shown => (
              <Box key={`about-${shown.hotkey}`} display="none" hover={{ scope: `about-${shown.hotkey}`, display: 'flex' }}>
                <Text dimColor>
                  {shown.hotkey} {shown.label}: {shown.about}
                </Text>
              </Box>
            ))}
      </Box>
    )

    const resolvingItem = resolving === null ? undefined : ledger.items.find(item => item.project === resolving.project && item.id === resolving.id)
    const promotingItem = promoting === null ? undefined : ledger.items.find(item => item.project === promoting.project && item.id === promoting.id)
    const pickable = (project: string, except: string | null) =>
      ledger.topics.filter(topic => topic.project === project && topic.archivedAt === null && topic.id !== except).slice(0, PICKABLE)

    const isPrompting =
      resolving !== null || promoting !== null || naming !== null || picking !== null || merging !== null || clearing !== null || clearingItem !== null
    const prompts = (
      <Box flexDirection="column">
        {heldItem !== undefined && (
          <Box flexDirection="column">
            <Text bold>
              Moving {heldItem.id} {heldItem.title}: m on a session, an item in one, or a topic puts it there
            </Text>
            {!isPrompting && <Button plain key="cancel-move" hotkey="x" label="cancel move" onPress={() => update($, movingAtom, () => null)} />}
          </Box>
        )}
        {resolvingItem !== undefined && resolving !== null && (
          <Box flexDirection="column">
            <Text bold>Resolve {resolvingItem.id}: {resolvingItem.title}</Text>
            {Input !== undefined ? (
              <Input
                key="resolution"
                label="Resolution"
                placeholder="what was decided (optional)"
                submitLabel="resolve"
                autoFocus
                onSubmit={(value: string) => submitResolution($, resolving, value)}
              />
            ) : (
              <Button plain key="confirm-resolve" hotkey="y" label="resolve" onPress={() => submitResolution($, resolving, '')} />
            )}
            <Button plain hotkey="x" label="cancel" onPress={() => update($, resolvingAtom, () => null)} />
          </Box>
        )}
        {promotingItem !== undefined && promoting !== null && (
          <Box flexDirection="column">
            <Text bold>Create a decision bead for {promotingItem.id} in {projectName(promotingItem.project)}?</Text>
            <Box columnGap={2}>
              <Button plain hotkey="y" label="create" onPress={() => promote($, promoting)} />
              <Button plain hotkey="x" label="cancel" onPress={() => update($, promotingAtom, () => null)} />
            </Box>
          </Box>
        )}
        {naming !== null && Input !== undefined && (
          <Box flexDirection="column">
            <Text bold>{naming.purpose === 'new-topic' ? 'New topic' : 'Rename'}</Text>
            <Input key="naming" label="Name" placeholder="a name" submitLabel="save" autoFocus onSubmit={(value: string) => submitName($, naming, value)} />
            <Button plain hotkey="x" label="cancel" onPress={() => update($, namingAtom, () => null)} />
          </Box>
        )}
        {picking !== null && (
          <Box flexDirection="column">
            <Text bold>{pickedTopic === null ? `Add ${picking.session} to a topic:` : `Move ${picking.session} to:`}</Text>
            {pickable(picking.project, pickedTopic).map((topic, index) => (
              <Button plain key={`pick-${topic.id}`} hotkey={String(index + 1)} label={topic.name} onPress={() => pickTopic($, picking, topic.id)} />
            ))}
            {pickedTopic !== null && (
              <Button plain key="pick-unsorted" hotkey="0" label="Unsorted" onPress={() => pickTopic($, picking, null)} />
            )}
            {Input !== undefined && (
              <Input key="pick-new" label="New topic" placeholder="a new topic's name" submitLabel="file" onSubmit={(value: string) => pickNewTopic($, picking, value)} />
            )}
            <Button plain hotkey="x" label="cancel" onPress={() => update($, pickingAtom, () => null)} />
          </Box>
        )}
        {merging !== null && (
          <Box flexDirection="column">
            <Text bold>Merge {ledger.topics.find(topic => topic.project === merging.project && topic.id === merging.topic)?.name ?? merging.topic} into:</Text>
            {pickable(merging.project, merging.topic).map((topic, index) => (
              <Button plain key={`merge-${topic.id}`} hotkey={String(index + 1)} label={topic.name} onPress={() => mergeInto($, merging, topic.id)} />
            ))}
            <Button plain hotkey="x" label="cancel" onPress={() => update($, mergingAtom, () => null)} />
          </Box>
        )}
        {clearingItem !== null && (
          <Box flexDirection="column">
            <Text bold>
              Clear {clearingItem.id} {ledger.items.find(item => item.project === clearingItem.project && item.id === clearingItem.id)?.title ?? ''}
              {' '}from the ledger? A bead in {TRACKER.name} is untouched.
            </Text>
            <Box columnGap={2}>
              <Button plain key="confirm-clear-item" hotkey="y" label="clear" onPress={() => clearOneItem($, clearingItem)} />
              <Button plain key="cancel-clear-item" hotkey="x" label="cancel" onPress={() => update($, clearingItemAtom, () => null)} />
            </Box>
          </Box>
        )}
        {clearing !== null && (
          <Box flexDirection="column">
            <Text bold>{clearQuestion(clearing.tier, clearSummary(ledger, clearing))}</Text>
            <Box columnGap={2}>
              <Button plain key="confirm-clear" hotkey="y" label="clear" onPress={() => clear($, clearing)} />
              <Button plain hotkey="x" label="cancel" onPress={() => update($, clearingAtom, () => null)} />
            </Box>
          </Box>
        )}
      </Box>
    )

    const body = lines.map((line, index) => {
      switch (line.line) {
        case 'heading':
          return <Text key={`h${index}`} bold>{line.text}</Text>
        case 'fold':
          return <Text key={`f${index}`} dimColor>{line.text}</Text>
        case 'tier': {
          const counted = line.counts === '' ? '' : `  ${line.counts}`
          return (
            <Button
              plain
              key={JSON.stringify(line.key)}
              label={`${mark(line.key)}${line.label}${counted}`}
              onPress={() => press($, line.key)}
            />
          )
        }
        case 'item': {
          const key: RowKey = { row: 'item', project: line.item.project, id: line.item.id }
          const row = (
            <Button
              plain
              key={JSON.stringify(key)}
              label={`${mark(key)}${indent}${rowLabel(line.item, isCarriedOver(line.item, sessionId))}`}
              onPress={() => press($, key)}
            />
          )
          if (detail === null || detail.key.project !== key.project || detail.key.id !== key.id) return row
          const pad = `${indent}    `
          const decision = line.item.kind === 'decision' ? line.item : undefined
          const awaiting = decision === undefined ? null : answerLine(decision)
          const reply = decision === undefined ? null : replyText(decision)
          const options = decision?.status === 'open' ? decision.options : []
          // A prompt open in the pane numbers its own choices with the
          // digits; the options give theirs up meanwhile, so a digit presses
          // the prompt's choice and never sends an answer by surprise.
          const optionRows =
            decision === undefined || options.length === 0 ? null : (
              <Box key={`${JSON.stringify(key)}+options`} flexDirection="column" paddingLeft={pad.length}>
                {awaiting !== null && <Text dimColor>{awaiting}</Text>}
                {reply !== null &&
                  wrapDetail(reply, width - pad.length - 2).map((part, at) => (
                    <Text key={`r${at}`} dimColor>
                      {'  '}
                      {part}
                    </Text>
                  ))}
                {options.map((option, at) => (
                  <Button
                    plain
                    key={`option ${decision.project} ${decision.id} ${at}`}
                    hotkey={!isPrompting && at < PICKABLE ? String(at + 1) : undefined}
                    label={!isPrompting && at < PICKABLE ? option : `${at + 1}. ${option}`}
                    onPress={() => void answerWith($, decision, option)}
                  />
                ))}
                <Button plain key={`option ${decision.project} ${decision.id} else`} label="Something else…" onPress={() => draftReply($, decision)} />
              </Box>
            )
          const text =
            line.item.kind === 'decision'
              ? [...(optionRows === null ? [awaiting, reply] : []), decisionDetail(line.item, ledger.sessions)]
                  .filter(part => part !== null)
                  .join('\n')
              : detail.text === null
                ? `Asking ${TRACKER.name}…`
                : detail.isFailed
                  ? `${detail.text}\nCached: ${line.item.title} [${line.item.status}]`
                  : detail.text
          return (
            <Box key={`${JSON.stringify(key)}+detail`} flexDirection="column">
              {row}
              {optionRows}
              {wrapDetail(text, width - pad.length).map((part, at) =>
                detail.isFailed && at === 0 ? (
                  <Text key={`d${at}`} color="red">
                    {pad}
                    {part}
                  </Text>
                ) : (
                  <Text key={`d${at}`} dimColor>
                    {pad}
                    {part}
                  </Text>
                ),
              )}
            </Box>
          )
        }
      }
    })

    return (
      <Box flexDirection="column">
        {header}
        {error !== null && <Text color="red">Ledger error: {error}</Text>}
        {trackerFailure !== null && (
          <Text color="yellow">
            {TRACKER.name} did not answer ({trackerFailure}); bead statuses may be stale
          </Text>
        )}
        {keys}
        {!e.props.isFocused && <Text dimColor>Keys are off: press ctrl+x then tab to use them (esc returns).</Text>}
        {prompts}
        {body}
        {shownItems.some(item => isOutstanding(item) && isCarriedOver(item, sessionId)) && (
          <Text dimColor>↩ recorded in another session</Text>
        )}
      </Box>
    )
  })
}
