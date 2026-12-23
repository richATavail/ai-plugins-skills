import type { Counts, Excerpt, FindingView, RunChoice, RunView, Severity } from '../types'

const SEVERITIES: Severity[] = ['high', 'medium', 'low']

// A reviewer interrupted mid-write leaves a cut-off last line, without the
// newline that ends a whole one; that is dropped, as the report renderer does.
// Any other line that cannot be read is counted: the renderer refuses the file,
// while the pane shows the rest and says how many are missing.
function readLines(text: string): { records: Record<string, unknown>[]; damaged: number } {
  const lines = text.split('\n').filter(line => line.trim() !== '')
  const isCut = !text.endsWith('\n')
  const out: Record<string, unknown>[] = []
  let damaged = 0
  lines.forEach((line, index) => {
    try {
      const value: unknown = JSON.parse(line)
      if (value !== null && typeof value === 'object' && !Array.isArray(value)) {
        out.push(value as Record<string, unknown>)
      } else {
        damaged += 1
      }
    } catch {
      if (!isCut || index !== lines.length - 1) damaged += 1
    }
  })
  return { records: out, damaged }
}

function isRecord(value: unknown): boolean {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
}

function str(value: unknown, fallback = ''): string {
  return typeof value === 'string' ? value : fallback
}

function toFinding(raw: Record<string, unknown>): FindingView | null {
  const severity = raw.severity
  if (severity !== 'high' && severity !== 'medium' && severity !== 'low') return null
  return {
    id: str(raw.id),
    severity,
    status: str(raw.status, 'open'),
    dimension: str(raw.dimension),
    file: str(raw.file),
    line: typeof raw.line === 'number' ? raw.line : 0,
    summary: str(raw.summary),
    failureScenario: str(raw.failure_scenario),
    verdict: str(raw.verdict),
    evidence: str(raw.evidence),
    alsoAt: Array.isArray(raw.also_at) ? raw.also_at.filter((p): p is string => typeof p === 'string') : [],
  }
}

/**
 * Build the view of a run from the text of `run.json`, `findings.jsonl` and
 * `checks.jsonl`. `root` is the repository root the finding paths are
 * relative to.
 */
export function buildRun(runText: string, findingsText: string, checksText = '', root = ''): RunView {
  const meta = JSON.parse(runText) as Record<string, unknown>
  const read = readLines(findingsText)
  const all = read.records.map(toFinding).filter((f): f is FindingView => f !== null)
  // Refuted findings (`invalid`) are not live: they stay out of every count.
  const findings = all
    .filter(f => f.status !== 'invalid')
    .sort(
      (a, b) =>
        SEVERITIES.indexOf(a.severity) - SEVERITIES.indexOf(b.severity) ||
        a.id.localeCompare(b.id, 'en', { numeric: true }),
    )
  const counts: Counts = { high: 0, medium: 0, low: 0 }
  for (const f of findings) counts[f.severity] += 1
  return {
    runId: str(meta.run_id),
    state: str(meta.state, 'unknown'),
    closed: isRecord(meta.closed),
    review: str(meta.review),
    mode: str(meta.mode),
    variant: str(meta.variant),
    target: str(meta.target, 'change'),
    counts,
    findings,
    unreadable: read.damaged + read.records.length - all.length,
    checks: readLines(checksText).records.length,
    root,
  }
}

/** The status-line text, e.g. `review: 3H 5M 2L · running`. */
export function statusText(run: RunView): string {
  const { high, medium, low } = run.counts
  return `review: ${high}H ${medium}M ${low}L · ${run.state}`
}

/** Cut `text` to at most `width` cells, ending in an ellipsis when it was cut. */
export function clip(text: string, width: number): string {
  if (width < 2) return text.slice(0, Math.max(0, width))
  return text.length <= width ? text : `${text.slice(0, width - 1)}…`
}

/** The findings to list: all of them, or only those of one severity. */
export function filterFindings(findings: FindingView[], filter: Severity | null): FindingView[] {
  return filter === null ? findings : findings.filter(f => f.severity === filter)
}

/**
 * The id `delta` places after `selected` in `findings`, staying at the ends.
 * With nothing (or something no longer listed) selected, the first finding
 * going forward and the last going back.
 */
export function stepSelection(findings: FindingView[], selected: string | null, delta: 1 | -1): string | null {
  if (findings.length === 0) return null
  const at = findings.findIndex(f => f.id === selected)
  if (at < 0) return (delta === 1 ? findings[0] : findings[findings.length - 1])?.id ?? null
  const next = Math.min(findings.length - 1, Math.max(0, at + delta))
  return findings[next]?.id ?? null
}

// The segments of `path`, or null when `..` climbs above its start.
function segments(path: string): string[] | null {
  const out: string[] = []
  for (const part of path.split('/')) {
    if (part === '' || part === '.') continue
    if (part === '..') {
      if (out.pop() === undefined) return null
    } else out.push(part)
  }
  return out
}

/**
 * The absolute path of a finding's file, or null when it is empty or leads
 * outside `root`. A finding is model output, so its path is untrusted: this
 * is the only route from one to a file the pane reads or opens.
 */
export function resolveInside(root: string, file: string): string | null {
  if (file === '' || file.includes('\0') || !root.startsWith('/')) return null
  const base = segments(root)
  if (base === null) return null
  const full = segments(file.startsWith('/') ? file : `${root}/${file}`)
  if (full === null || full.length <= base.length) return null
  if (base.some((part, i) => full[i] !== part)) return null
  return `/${full.join('/')}`
}

/** `editor` with the arguments that open `path` at `line` (no line when 0). */
export function editorArgv(editor: string, path: string, line: number): string[] {
  const base = editor.slice(editor.lastIndexOf('/') + 1)
  const at = line > 0
  if (editor.includes('Zed.app/') || base === 'zed' || base === 'zeditor') {
    return [editor, at ? `${path}:${line}` : path]
  }
  if (['idea', 'pycharm', 'webstorm', 'clion', 'rustrover', 'goland', 'rubymine', 'phpstorm'].includes(base)) {
    return at ? [editor, '--line', String(line), path] : [editor, path]
  }
  if (['code', 'cursor', 'codium', 'windsurf'].includes(base)) {
    return at ? [editor, '-g', `${path}:${line}`] : [editor, path]
  }
  return [editor, path]
}

/**
 * The configuration files that may set `[pane].editor`, most specific
 * first, so the first that sets it wins. They are the review skill's own
 * layers read in reverse: the repository's personal and shared files,
 * the person's `~/.claude/adversarial-review.toml`, then the defaults the
 * plugin ships beside the skill. `home` is undefined where `HOME` is not
 * set, and the person's file is then skipped.
 *
 * @example
 * editorConfigFiles('/r', '/u', '/p')
 * // ['/r/.claude/adversarial-review.local.toml', '/r/.claude/adversarial-review.toml',
 * //  '/u/.claude/adversarial-review.toml', '/p/skills/adversarial-review/config.toml']
 */
export function editorConfigFiles(root: string, home: string | undefined, pluginRoot: string): string[] {
  return [
    `${root}/.claude/adversarial-review.local.toml`,
    `${root}/.claude/adversarial-review.toml`,
    ...(home === undefined ? [] : [`${home}/.claude/adversarial-review.toml`]),
    `${pluginRoot}/skills/adversarial-review/config.toml`,
  ]
}

/** The `editor = "..."` setting from a config file's text, if it is plausible. */
export function parseEditor(toml: string): string | null {
  const m = /^\s*editor\s*=\s*"([^"\n]+)"/m.exec(toml)
  const value = m?.[1]
  return value !== undefined && /^[A-Za-z0-9._/ -]+$/.test(value) && value.trim() !== '' ? value : null
}

/** The cited `line` (1-based) in `text` with up to `radius` lines each side, or null when out of range. */
export function excerpt(
  text: string,
  line: number,
  radius = 6,
): Pick<Excerpt, 'before' | 'cited' | 'after' | 'startLine'> | null {
  const lines = text.split('\n')
  if (!Number.isInteger(line) || line < 1 || line > lines.length) return null
  const start = Math.max(1, line - radius)
  const end = Math.min(lines.length, line + radius)
  return {
    before: lines.slice(start - 1, line - 1).join('\n'),
    cited: lines[line - 1] ?? '',
    after: lines.slice(line, end).join('\n'),
    startLine: start,
  }
}

/** A horizontal divider `width` cells across. */
export function rule(width: number): string {
  return '─'.repeat(Math.max(1, width))
}

/** Run ids from directory names, newest first (ids start with a UTC timestamp). */
export function runIds(names: string[], limit: number): string[] {
  return names
    .filter(n => /^\d{8}T\d{6}Z-/.test(n))
    .sort()
    .reverse()
    .slice(0, limit)
}

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']

/**
 * The local date and time a run started, e.g. `Oct 9, 3:11 AM`, read from the
 * UTC timestamp its id starts with; the id itself when it has none.
 */
export function runWhen(id: string): string {
  const m = /^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})Z-/.exec(id)
  if (m === null) return id
  const d = new Date(Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3]), Number(m[4]), Number(m[5]), Number(m[6])))
  const hour = d.getHours()
  const minute = String(d.getMinutes()).padStart(2, '0')
  return `${MONTHS[d.getMonth()]} ${d.getDate()}, ${hour % 12 === 0 ? 12 : hour % 12}:${minute} ${hour < 12 ? 'AM' : 'PM'}`
}

/**
 * One line a person can tell a run by: when it started, where it stands, and
 * what it was asked (its goal, else its scope, else the kind of review).
 */
export function describeRun(id: string, runText: string, findingsText: string): RunChoice {
  const meta = JSON.parse(runText) as Record<string, unknown>
  const live = readLines(findingsText).records.filter(f => f.status !== 'invalid')
  const open = live.filter(f => f.status === undefined || f.status === 'open').length
  const deferred = live.filter(f => f.status === 'deferred').length
  const state = str(meta.state, 'unknown')
  const standing = isRecord(meta.closed)
    ? 'closed'
    : state === 'running'
      ? 'running'
      : open > 0 ? `${open} open` : deferred > 0 ? 'deferred' : 'resolved'
  const asked = [str(meta.goal), str(meta.scope), str(meta.review)].map(s => s.replace(/\s+/g, ' ').trim()).find(s => s !== '')
  return { id, when: runWhen(id), standing, text: asked ?? '' }
}

/** A chooser row for `run`, cut to `width` cells with the goal or scope giving way first. */
export function choiceLabel(run: RunChoice, width: number, current: boolean): string {
  const mark = current ? ' ◂' : ''
  const head = `${run.when} · ${run.standing}`
  const room = width - head.length - mark.length - 3
  const text = run.text === '' || room < 4 ? '' : ` · ${clip(run.text, room)}`
  return clip(`${head}${text}${mark}`, width)
}

/**
 * The folder of run `runId` under `root`, or null when either is not what it
 * must be. Deleting is the one thing the pane does to the disk, and a run id
 * is read from a directory listing, so the folder is built from a strict id
 * and an absolute root, never from a path taken as given.
 */
export function runDirectory(root: string, runId: string): string | null {
  if (!root.startsWith('/') || root.includes('\0')) return null
  if (root.split('/').some(part => part === '.' || part === '..')) return null
  if (!/^\d{8}T\d{6}Z-[A-Za-z0-9]+$/.test(runId)) return null
  return `${root.replace(/\/+$/, '')}/.adversarial-review/${runId}`
}
