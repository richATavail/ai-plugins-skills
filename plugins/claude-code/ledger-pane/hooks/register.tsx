/**
 * The ledger pane: a project's outstanding decisions and beads, kept
 * across sessions in one SQLite database (`store.ts`).
 *
 * Items arrive three ways: `bd` commands any loop of the session runs
 * (beads), the AskUserQuestion dialog (decisions, answered or not), and
 * the `record_decision` tool Claude calls for decisions raised in prose.
 * The person works the list from the pane, and what they change there is
 * told to Claude with their next prompt.
 *
 * Every capture hook runs the tool first and records afterwards, and a
 * failure to record is logged and shown in the pane, never raised: a
 * broken ledger must not block, alter or fail a tool call.
 */
import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register } from 'claude-code'

import type { DecisionItem, Item, ItemKey } from '../types'
import { askedQuestions, bdChanges, createdIds, mentionedIds, shownBeads } from './capture'
import type { BdChange } from './capture'
import {
  PROMPT_SECTION,
  TOOL_SCHEMA,
  decisionList,
  isCarriedOver,
  isOutstanding,
  isSameKey,
  noteText,
  projectName,
  promotionDescription,
  rowLabel,
  settledCount,
  toolRequest,
  viewOf,
} from './model'
import * as store from './store'
import type { BeadState, Runner } from './store'

const PANE = 'ledger'
const TOOL = 'record_decision'
const TOOL_NAME = 'mcp__ledger-pane__record_decision'
const TOOL_PATTERN = /^mcp__ledger-pane__record_decision$/
const SECTION_ID = 'ledger-pane:decisions'
const DB_FOLDER = '.claude/ledger-pane'
const SQLITE_TIMEOUT_MS = 15_000
const BD_TIMEOUT_MS = 15_000
const DAY_MS = 86_400_000
// A Button draws two brackets and their padding around its label.
const BUTTON_CHROME = 6

const itemsAtom = atom({ plugin: 'ledger-pane', key: 'items' } as const, [])
const projectAtom = atom({ plugin: 'ledger-pane', key: 'project' } as const, null)
const errorAtom = atom({ plugin: 'ledger-pane', key: 'error' } as const, null)
const selectedAtom = atom({ plugin: 'ledger-pane', key: 'selected' } as const, null)
const settledAtom = atom({ plugin: 'ledger-pane', key: 'isShowingSettled' } as const, false)
const allAtom = atom({ plugin: 'ledger-pane', key: 'isShowingAllProjects' } as const, false)
const resolvingAtom = atom({ plugin: 'ledger-pane', key: 'resolving' } as const, null)
const promotingAtom = atom({ plugin: 'ledger-pane', key: 'promoting' } as const, null)

// Set at session start, and again after a reload runs it anew. `dbPath`
// stays null when the database could not be opened, which turns every
// capture off.
let dbPath: string | null = null
let sessionId = ''
// Each project's `bd` issue prefix, or null where `bd` gave none.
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

/**
 * Records a failure where the person can find it: the debug log always,
 * and the pane, which shows the latest one.
 */
async function fail($: EngineInterface, where: string, error: unknown): Promise<void> {
  const message = error instanceof Error ? error.message : String(error)
  $.ui.log(`ledger-pane: ${where}: ${message}`, { to: 'debug' })
  await update($, errorAtom, () => `${where}: ${message}`)
}

/** Reads every project's items into the state the pane draws from. */
async function reload($: EngineInterface): Promise<void> {
  if (dbPath === null) return
  try {
    const items = await store.load(runner($), null)
    await update($, itemsAtom, () => items)
  } catch (error) {
    await fail($, 'reading the ledger', error)
  }
}

/**
 * Opens the database, names the session's project, prunes what has aged
 * out, and asks `bd` for the current state of the project's tracked beads.
 */
async function start($: EngineInterface, retentionDays: number): Promise<void> {
  sessionId = await $.session.id()
  const repo = await $.session.repo()
  const project = repo?.root ?? (await $.session.root())
  await update($, projectAtom, () => project)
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
    await store.ensureProject(run, project, repo?.remote ?? null, now())
    await store.prune(run, new Date(Date.now() - retentionDays * DAY_MS).toISOString())
    await update($, errorAtom, () => null)
  } catch (error) {
    dbPath = null
    await fail($, 'opening the ledger', error)
    return
  }
  await refreshTracked($, project)
  await reload($)
}

/** The project's `bd` issue prefix, asked once per project. */
async function prefixOf($: EngineInterface, project: string): Promise<string | null> {
  if (prefixes.has(project)) return prefixes.get(project) ?? null
  let prefix: string | null = null
  try {
    const ran = await $.process.run(['bd', 'config', 'get', 'issue_prefix'], { cwd: project, timeoutMs: BD_TIMEOUT_MS })
    const text = ran.stdout.trim()
    if (ran.exitCode === 0 && /^[\w-]+$/.test(text)) prefix = text
  } catch {
    // No bd here: the project has no prefix, and bare IDs are not read.
  }
  prefixes.set(project, prefix)

  return prefix
}

/** What `bd show --json` says of `ids`, or null when `bd` did not answer. */
async function showBeads($: EngineInterface, project: string, ids: readonly string[]): Promise<BeadState[] | null> {
  try {
    const ran = await $.process.run(['bd', 'show', '--json', ...ids], { cwd: project, timeoutMs: BD_TIMEOUT_MS })
    return shownBeads(ran.stdout)
  } catch {
    return null
  }
}

/** Asks `bd` about every tracked bead of the project and writes what it says. */
async function refreshTracked($: EngineInterface, project: string): Promise<void> {
  try {
    const run = runner($)
    const ids = await store.trackedBeads(run, project)
    if (ids.length === 0) return
    const shown = await showBeads($, project, ids)
    if (shown === null) return
    const missing = ids.filter(id => !shown.some(bead => bead.id === id))
    await store.refreshBeads(run, project, shown, missing, now())
  } catch (error) {
    await fail($, 'refreshing beads', error)
  }
}

/**
 * Records what a shell command's `bd` calls did: each bead it created is
 * tracked, and each tracked bead its output names is refreshed. IDs come
 * from the output, never the command, since `bd` accepts a prefix of one.
 */
async function captureShell($: EngineInterface, changes: readonly BdChange[], stdout: string): Promise<void> {
  const project = await read($, projectAtom)
  if (project === null) return
  const run = runner($)
  const prefix = await prefixOf($, project)
  const isCreating = changes.includes('create') || changes.includes('q')
  const created = isCreating ? createdIds(stdout, prefix ?? '') : []
  const tracked = await store.trackedBeads(run, project)
  const mentioned = prefix === null ? [] : mentionedIds(stdout, prefix).filter(id => tracked.includes(id))
  const asked = [...new Set([...created, ...mentioned])]
  if (asked.length === 0) return
  const shown = await showBeads($, project, asked)
  if (shown === null) return
  for (const id of created) {
    const bead = shown.find(one => one.id === id)
    if (bead !== undefined) await store.trackBead(run, project, bead, sessionId, now())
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
 * Records each question the dialog put: resolved with the person's answer,
 * or open when they left it unanswered. Claude saw the answers, so these
 * are not told back to it.
 */
async function captureQuestions(
  $: EngineInterface,
  questions: readonly { question: string; options?: readonly { label: string }[] }[],
  answers: Readonly<Record<string, unknown>> | undefined,
): Promise<void> {
  const project = await read($, projectAtom)
  if (project === null) return
  const run = runner($)
  for (const asked of askedQuestions(questions, answers)) {
    await store.openDecision(
      run,
      {
        project,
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

/** Serves one call of the `record_decision` tool: its answer, or a refusal. */
async function serveTool(
  $: EngineInterface,
  input: Readonly<Record<string, unknown>>,
): Promise<{ result: string } | { deny: string }> {
  const project = await read($, projectAtom)
  if (dbPath === null || project === null) {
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
          { project, title: request.title, options: request.options, source: 'tool', sessionId, status: 'open', resolution: null },
          'agent',
          now(),
        )
        await reload($)
        return { result: `Opened ${id}. Resolve it with this id once the person answers.` }
      }
      case 'resolve':
      case 'drop': {
        const change =
          request.action === 'resolve'
            ? ({ status: 'resolved', resolution: request.resolution } as const)
            : ({ status: 'dropped', resolution: request.reason } as const)
        const action = request.action === 'resolve' ? 'resolved' : 'dropped'
        const changed = await store.changeDecision(run, { project, id: request.id }, change, 'agent', action, sessionId, now())
        await reload($)
        return changed ? { result: `${action === 'resolved' ? 'Resolved' : 'Dropped'} ${request.id}.` } : { deny: `No decision ${request.id} in this project.` }
      }
      case 'list':
        await reload($)
        return { result: decisionList(await read($, itemsAtom), project) }
    }
  } catch (error) {
    await fail($, 'recording a decision', error)
    return { deny: `The decision ledger could not record that: ${error instanceof Error ? error.message : String(error)}` }
  }
}

/** The selected item, if it is still in the list. */
async function selectedItem($: EngineInterface): Promise<Item | undefined> {
  const selected = await read($, selectedAtom)
  return (await read($, itemsAtom)).find(item => isSameKey(item, selected))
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

async function select($: EngineInterface, item: Item): Promise<void> {
  await update($, selectedAtom, () => ({ project: item.project, id: item.id }))
  await update($, resolvingAtom, () => null)
  await update($, promotingAtom, () => null)
}

/** r: asks for the selected open decision's resolution. */
async function askResolution($: EngineInterface): Promise<void> {
  const item = await selectedItem($)
  if (item?.kind !== 'decision' || item.status !== 'open') {
    $.ui.toast('Select an open decision to resolve.')
    return
  }
  await update($, promotingAtom, () => null)
  await update($, resolvingAtom, () => ({ project: item.project, id: item.id }))
}

async function submitResolution($: EngineInterface, key: ItemKey, text: string): Promise<void> {
  await update($, resolvingAtom, () => null)
  const item = (await read($, itemsAtom)).find(one => isSameKey(one, key))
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
  await update($, resolvingAtom, () => null)
  await update($, promotingAtom, () => ({ project: item.project, id: item.id }))
}

/**
 * y: creates a decision bead in the decision's own project, tracks it, and
 * links the decision to it.
 */
async function promote($: EngineInterface, key: ItemKey): Promise<void> {
  await update($, promotingAtom, () => null)
  const item = (await read($, itemsAtom)).find(one => isSameKey(one, key))
  if (item?.kind !== 'decision') return
  let ran
  try {
    ran = await $.process.run(
      ['bd', 'create', '--type=decision', `--title=${item.title}`, `--description=${promotionDescription(item)}`, '--silent'],
      { cwd: item.project, timeoutMs: BD_TIMEOUT_MS },
    )
  } catch (error) {
    $.ui.toast(`Could not run bd: ${String(error)}`)
    return
  }
  const id = ran.stdout.trim()
  if (ran.exitCode !== 0 || id === '' || /\s/.test(id)) {
    $.ui.toast(`bd create failed: ${(ran.stderr.trim() || ran.stdout.trim()).slice(0, 200)}`)
    return
  }
  try {
    const run = runner($)
    await store.trackBead(run, item.project, { id, title: item.title, status: 'open' }, sessionId, now())
    await store.changeDecision(run, item, { status: item.status, resolution: item.resolution, promotedTo: id }, 'person', 'promoted', sessionId, now())
    $.ui.toast(`Promoted ${item.id} to ${id}.`)
  } catch (error) {
    await fail($, 'recording a promotion', error)
  }
  await reload($)
}

/** /ledger: opens the pane, or closes it when it is open. */
async function togglePane($: EngineInterface): Promise<string> {
  if ((await $.ui.panes()).some(pane => pane.id === PANE)) {
    await $.ui.close({ id: PANE })
    return 'Ledger closed.'
  }
  const project = await read($, projectAtom)
  if (project !== null) await refreshTracked($, project)
  await reload($)
  await $.ui.open({ id: PANE, title: 'Ledger', focus: true })

  return 'Ledger opened.'
}

export const register: Register = (on, options) => {
  const retentionDays = typeof options.retention_days === 'number' && options.retention_days > 0 ? options.retention_days : 90

  on('session.start', async ($, e, next) => {
    await $.command.register({ name: 'ledger', description: 'Show or hide the outstanding decisions and beads of this project' })
    await $.tool.register({
      name: TOOL,
      description:
        'Records a decision the person is asked to make, so it is tracked in their ledger pane: open it before ' +
        'asking, resolve or drop it once they answer, list the open ones. Not for AskUserQuestion questions, ' +
        'which are recorded on their own.',
      inputSchema: TOOL_SCHEMA,
      isDeferred: false,
    })
    await start($, retentionDays)

    return next(e)
  })

  on('command.run', { command: 'ledger' }, async $ => ({ text: await togglePane($) }))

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
    let text: string | null = null
    try {
      text = noteText(await store.takeNotes(runner($), sessionId))
    } catch (error) {
      await fail($, 'reading the pane’s changes', error)
    }

    return next(text === null ? e : { ...e, context: [...(e.context ?? []), text] })
  })

  on('tool.call', { tool: 'Bash' }, async ($, e, next) => {
    const result = await next(e)
    if (e.tool !== 'Bash' || dbPath === null || 'deny' in result) return result
    const changes = bdChanges(e.command)
    if (changes.length === 0) return result
    try {
      await captureShell($, changes, (result.result as { stdout?: string }).stdout ?? '')
    } catch (error) {
      await fail($, 'recording beads', error)
    }

    return result
  })

  on('tool.call', { tool: 'AskUserQuestion' }, async ($, e, next) => {
    const result = await next(e)
    if (e.tool !== 'AskUserQuestion' || dbPath === null) return result
    const answers = 'deny' in result ? undefined : (result.result as { answers?: Readonly<Record<string, unknown>> }).answers
    try {
      await captureQuestions($, e.questions, answers)
    } catch (error) {
      await fail($, 'recording questions', error)
    }

    return result
  })

  // The matcher takes built-in names or a pattern; a registered tool is matched by pattern.
  on('tool.call', { tool: TOOL_PATTERN }, async ($, e) => serveTool($, e as unknown as Readonly<Record<string, unknown>>))

  on('ui.render', { component: 'Pane', requestId: PANE }, async ($, e) => {
    const elements = $.ui.resolve(e)
    const { Box, Button, Text } = elements
    // Mobile has no text field; a resolution is then recorded without words.
    const Input = 'Input' in elements ? elements.Input : undefined
    const items = await read($, itemsAtom)
    const project = await read($, projectAtom)
    const error = await read($, errorAtom)
    const selected = await read($, selectedAtom)
    const isShowingSettled = await read($, settledAtom)
    const isShowingAllProjects = await read($, allAtom)
    const resolving = await read($, resolvingAtom)
    const promoting = await read($, promotingAtom)
    const width = Math.max(10, e.props.bodyColumns - BUTTON_CHROME)
    const viewOptions = { project, isShowingSettled, isShowingAllProjects }
    const view = viewOf(items, viewOptions)
    const hidden = isShowingSettled ? 0 : settledCount(items, viewOptions)
    const chosen = items.find(item => isSameKey(item, selected))

    const row = (item: Item) => (
      <Button
        plain
        key={`${item.project}\n${item.id}`}
        label={`${isSameKey(item, selected) ? '▸' : ' '}${rowLabel(item, isShowingAllProjects, isCarriedOver(item, sessionId), width - 2)}`}
        onPress={() => select($, item)}
      />
    )

    const decisions = view.outstanding.filter(item => item.kind === 'decision').length
    const header = (
      <Box flexDirection="column">
        <Text bold>
          {project === null ? 'Ledger' : isShowingAllProjects ? 'Ledger · all projects' : `Ledger · ${projectName(project)}`}
        </Text>
        <Text dimColor>
          {decisions} open decision{decisions === 1 ? '' : 's'} · {view.outstanding.length - decisions} bead
          {view.outstanding.length - decisions === 1 ? '' : 's'}
        </Text>
      </Box>
    )

    const keys = (
      <Box flexWrap="wrap" columnGap={2}>
        {chosen?.kind === 'decision' && chosen.status === 'open' && (
          <Button plain hotkey="r" label="resolve" onPress={() => askResolution($)} />
        )}
        {chosen !== undefined && isOutstanding(chosen) && (
          <Button plain hotkey="d" label={chosen.kind === 'bead' ? 'untrack' : 'drop'} onPress={() => dropSelected($)} />
        )}
        {chosen?.kind === 'decision' && chosen.status !== 'open' && (
          <Button plain hotkey="o" label="reopen" onPress={() => reopenSelected($)} />
        )}
        {chosen?.kind === 'decision' && chosen.promotedTo === null && (
          <Button plain hotkey="p" label="promote" onPress={() => askPromotion($)} />
        )}
        <Button plain hotkey="s" label={isShowingSettled ? 'hide settled' : 'settled'} onPress={() => update($, settledAtom, isOn => !isOn)} />
        <Button plain hotkey="a" label={isShowingAllProjects ? 'this project' : 'all projects'} onPress={() => update($, allAtom, isOn => !isOn)} />
      </Box>
    )

    const resolvingItem = items.find(item => isSameKey(item, resolving))
    const promotingItem = items.find(item => isSameKey(item, promoting))

    return (
      <Box flexDirection="column">
        {header}
        {error !== null && <Text color="red">Ledger error: {error}</Text>}
        {keys}
        {!e.props.isFocused && <Text dimColor>Keys are off: press ctrl+x then tab to use them (esc returns).</Text>}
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
              <Button plain hotkey="y" label="resolve" onPress={() => submitResolution($, resolving, '')} />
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
        <Text bold>Outstanding</Text>
        {view.outstanding.length === 0 && <Text dimColor>Nothing outstanding.</Text>}
        {view.outstanding.map(row)}
        {view.outstanding.some(item => isCarriedOver(item, sessionId)) && (
          <Text dimColor>↩ recorded in an earlier session</Text>
        )}
        {isShowingSettled ? (
          <Box flexDirection="column">
            <Text bold>Settled</Text>
            {view.settled.length === 0 && <Text dimColor>Nothing settled.</Text>}
            {view.settled.map(row)}
          </Box>
        ) : (
          hidden > 0 && <Text dimColor>{hidden} settled; s shows them.</Text>
        )}
      </Box>
    )
  })
}
