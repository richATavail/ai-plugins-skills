import type { Counts, Excerpt, FindingView, RunView, Severity } from '../types'

const SEVERITIES: Severity[] = ['high', 'medium', 'low']

// A reviewer interrupted mid-write leaves a cut-off last line; it is the only
// line allowed to fail to parse, mirroring the report renderer.
function parseLines(text: string): Record<string, unknown>[] {
  const lines = text.split('\n').filter(line => line.trim() !== '')
  const out: Record<string, unknown>[] = []
  lines.forEach((line, index) => {
    try {
      const value: unknown = JSON.parse(line)
      if (value !== null && typeof value === 'object' && !Array.isArray(value)) {
        out.push(value as Record<string, unknown>)
      }
    } catch (error) {
      if (index !== lines.length - 1) throw error
    }
  })
  return out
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
  const all = parseLines(findingsText)
    .map(toFinding)
    .filter((f): f is FindingView => f !== null)
  // Refuted findings (`invalid`) are not live: they stay out of every count.
  const findings = all
    .filter(f => f.status !== 'invalid')
    .sort(
      (a, b) =>
        SEVERITIES.indexOf(a.severity) - SEVERITIES.indexOf(b.severity) ||
        a.id.localeCompare(b.id),
    )
  const counts: Counts = { high: 0, medium: 0, low: 0 }
  for (const f of findings) counts[f.severity] += 1
  return {
    runId: str(meta.run_id),
    state: str(meta.state, 'unknown'),
    review: str(meta.review),
    mode: str(meta.mode),
    variant: str(meta.variant),
    counts,
    findings,
    checks: parseLines(checksText).length,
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
