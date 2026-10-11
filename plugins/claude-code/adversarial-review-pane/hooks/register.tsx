import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register } from 'claude-code'

import type { FindingView, RunChoice, RunView, Severity } from '../types'
import {
  buildRun,
  choiceLabel,
  clip,
  describeRun,
  editorArgv,
  excerpt,
  filterFindings,
  parseEditor,
  resolveInside,
  rule,
  runDirectory,
  runIds,
  statusText,
  stepSelection,
} from './summary'

const PANE = 'adversarial-review'
const OUTPUT = '.adversarial-review'
const POLL_MS = 2000
const WIDE = 90
const LIST_WIDTH = 36
const GUTTER = 2
const RUN_CHOICES = 8

const runAtom = atom({ plugin: 'adversarial-review-pane', key: 'run' } as const, null)
const selectedAtom = atom({ plugin: 'adversarial-review-pane', key: 'selected' } as const, null)
const filterAtom = atom({ plugin: 'adversarial-review-pane', key: 'filter' } as const, null)
const pickingAtom = atom({ plugin: 'adversarial-review-pane', key: 'picking' } as const, false)
const pinnedAtom = atom({ plugin: 'adversarial-review-pane', key: 'pinned' } as const, null)
const deletingAtom = atom({ plugin: 'adversarial-review-pane', key: 'deleting' } as const, null)
const runsAtom = atom({ plugin: 'adversarial-review-pane', key: 'runs' } as const, [])
const choicesAtom = atom({ plugin: 'adversarial-review-pane', key: 'choices' } as const, [])
const excerptAtom = atom({ plugin: 'adversarial-review-pane', key: 'excerpt' } as const, null)

// Zed's own command-line tool. A bare `zed` on PATH may be something else
// entirely (OpenZFS ships a daemon of that name), so it is never trusted.
const ZED_CLI = '/Applications/Zed.app/Contents/MacOS/cli'
const EDITOR_FALLBACKS = ['idea', 'code']

// The session may start in a subdirectory, and the output directory sits at
// the repository root, so look in the working directory and each parent.
function candidates(cwd: string): string[] {
  const dirs: string[] = []
  let dir = cwd
  while (dir !== '' && dir !== '/') {
    dirs.push(dir)
    dir = dir.slice(0, dir.lastIndexOf('/'))
  }
  dirs.push('/')
  return dirs
}

type Files = {
  root: string
  runText: string
  findingsText: string
  checksText: string
  runs: string[]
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

async function readRun($: EngineInterface, cwd: string, pinned: string | null): Promise<Files | null> {
  for (const dir of candidates(cwd)) {
    const root = dir === '/' ? '' : dir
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
    }
  }
  return null
}

let wasRunning = false
let lastSeen = ''
let lastCwd = ''
let pinnedRun: string | null = null
let pickerOpen = false
let editorCache: string | null | undefined

// Files may be mid-write or absent; a failed tick is retried by the next
// one, so nothing here is allowed to throw out of the timer.
async function poll($: EngineInterface, cwd: string): Promise<void> {
  lastCwd = cwd
  try {
    const files = await readRun($, cwd, pinnedRun)
    if (files === null) {
      $.ui.status(undefined)
      if (lastSeen !== '') {
        lastSeen = ''
        await update($, runAtom, () => null)
        await update($, runsAtom, () => [])
        await update($, choicesAtom, () => [])
      }
      return
    }
    const view = buildRun(files.runText, files.findingsText, files.checksText, files.root)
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

// Deleting a run is asked for first and done on y, after the run is read from
// the disk once more: the pane's copy may be a poll behind a reopened run.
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
  const dir = runDirectory(root, runId)
  if (dir === null) {
    $.ui.toast('Refused: that is not a run folder of this repository.')
    return
  }
  try {
    const fresh = buildRun(await $.fs.read(`${dir}/run.json`), '', '', root)
    if (fresh.runId !== runId || !fresh.closed || fresh.state === 'running') {
      $.ui.toast('Refused: the run is no longer closed.')
      return
    }
    const out = `${root}/${OUTPUT}`
    const current = (await readOptional($, `${out}/current`)).trim()
    const removed = await $.process.run(['rm', '-r', '--', dir])
    if (removed.exitCode !== 0) {
      $.ui.toast(`Could not delete the run: ${removed.stderr.trim()}`)
      return
    }
    if (current === runId) await $.process.run(['rm', '-f', '--', `${out}/current`])
    $.ui.toast(`Deleted run ${runId}.`)
  } catch {
    $.ui.toast('Could not read the run, so it was not deleted.')
    return
  }
  await switchRun($, null)
}

async function switchRun($: EngineInterface, id: string | null) {
  pinnedRun = id
  pickerOpen = false
  await update($, deletingAtom, () => null)
  lastSeen = ''
  await update($, pinnedAtom, () => id)
  await update($, pickingAtom, () => false)
  await update($, selectedAtom, () => null)
  await update($, excerptAtom, () => null)
  await update($, filterAtom, () => null)
  await poll($, lastCwd)
}

async function configuredEditor($: EngineInterface, root: string): Promise<string | null> {
  const home = await $.env.get('HOME')
  const files = [
    `${root}/.claude/adversarial-review.local.toml`,
    `${root}/.claude/adversarial-review.toml`,
    ...(home === undefined ? [] : [`${home}/.claude/skills/adversarial-review/config.toml`]),
  ]
  for (const file of files) {
    const found = parseEditor(await readOptional($, file))
    if (found !== null) return found
  }
  return null
}

async function onPath($: EngineInterface, name: string): Promise<boolean> {
  try {
    return (await $.process.run(['which', name])).exitCode === 0
  } catch {
    return false
  }
}

// A configured `[pane].editor` wins; otherwise Zed's CLI, then the first of a
// few common editors found on PATH.
async function findEditor($: EngineInterface, root: string): Promise<string | null> {
  if (editorCache !== undefined) return editorCache
  let found = await configuredEditor($, root)
  if (found === null && (await $.fs.exists(ZED_CLI))) found = ZED_CLI
  for (const name of EDITOR_FALLBACKS) {
    if (found === null && (await onPath($, name))) found = name
  }
  editorCache = found
  return found
}

function editorName(editor: string | null): string {
  return editor === null ? 'editor' : editor.includes('Zed.app/') ? 'zed' : editor.slice(editor.lastIndexOf('/') + 1)
}

async function openInEditor($: EngineInterface, root: string, f: FindingView | undefined): Promise<void> {
  if (f === undefined) return
  const path = resolveInside(root, f.file)
  if (path === null) {
    $.ui.toast(f.file === '' ? 'This finding has no file.' : `Not opening ${f.file}: it is outside the repository.`)
    return
  }
  const editor = await findEditor($, root)
  if (editor === null) {
    $.ui.toast('No editor found: set `editor` under [pane] in adversarial-review.local.toml.')
    return
  }
  try {
    const result = await $.process.run(editorArgv(editor, path, f.line))
    if (result.exitCode !== 0) $.ui.toast(`${editorName(editor)} exited ${result.exitCode}.`)
  } catch {
    $.ui.toast(`Could not start ${editorName(editor)}.`)
  }
}

export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    await $.command.register({
      name: 'review-pane',
      description: 'Show the findings of the latest /adversarial-review run',
    })
    $.clock.every(POLL_MS, () => {
      void poll($, e.cwd)
    })

    return next(e)
  })

  on('command.run', { command: 'review-pane' }, async $ => {
    await poll($, await $.session.cwd())
    // `focus` is a request the surface may refuse; the pane says so below when it does.
    await $.ui.open({ id: PANE, title: 'Adversarial review', focus: true, closeOnEscape: true })

    return { text: 'Adversarial review pane opened.' }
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
    const shownExcerpt = await read($, excerptAtom)

    if (view === null) {
      return (
        <Box>
          <Text dimColor>No adversarial-review run found in this repository.</Text>
          <Text dimColor>Start one with /adversarial-review; /adversarial-review-resolve --list shows past runs.</Text>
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
        <Text>
          {high} high · {medium} medium · {low} low
        </Text>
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
        <Button plain hotkey="r" label="runs" onPress={() => togglePicker($)} />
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
            {detail.severity} · {detail.dimension} · {detail.verdict} · {detail.status}
          </Text>
          <Text dimColor>{where}</Text>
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
        {!e.props.isFocused && <Text dimColor>Keys are off: press ctrl+x then tab to use them (esc returns).</Text>}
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
