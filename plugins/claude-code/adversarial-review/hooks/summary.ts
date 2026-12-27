import type { Counts, Excerpt, FindingView, GapView, RunChoice, RunView, Severity } from '../types'

const SEVERITIES: Severity[] = ['high', 'medium', 'low']

// A reviewer interrupted mid-write leaves a cut-off last line, without the
// newline that ends a whole one; that is dropped, as the report renderer does.
// Any other line that cannot be read is counted: the renderer refuses the file,
// while the pane shows the rest and says how many are missing.
function readLines(text: string): { records: Record<string, unknown>[]; places: number[]; damaged: number } {
  const lines = text.split('\n').filter(line => line.trim() !== '')
  const isCut = !text.endsWith('\n')
  const out: Record<string, unknown>[] = []
  // Which line each is, from 1.
  const places: number[] = []
  let damaged = 0
  lines.forEach((line, index) => {
    try {
      const value: unknown = JSON.parse(line)
      if (value !== null && typeof value === 'object' && !Array.isArray(value)) {
        out.push(value as Record<string, unknown>)
        places.push(index + 1)
      } else {
        damaged += 1
      }
    } catch {
      if (!isCut || index !== lines.length - 1) damaged += 1
    }
  })
  return { records: out, places, damaged }
}

function isRecord(value: unknown): boolean {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
}

function str(value: unknown, fallback = ''): string {
  return typeof value === 'string' ? value : fallback
}

function strings(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((one): one is string => typeof one === 'string') : []
}

function toFinding(raw: Record<string, unknown>, isVerifying: boolean): FindingView | null {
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
    alsoAt: strings(raw.also_at),
    ownSeverity: str(raw.own_severity),
    resolution: str(raw.resolution),
    settledCommand: str(raw.settled_command),
    settledShowed: str(raw.settled_showed),
    isUnverified: isVerifying && raw.verified !== true,
    isOlder: raw.older === true,
  }
}

/** The texts of `not_checked.jsonl` and `conclusions.jsonl`, null for a run from before there were any, and of `followed_up.jsonl`, where somebody wrote one. */
export type Said = { gaps: string | null; conclusions: string | null; followed?: string | null }

/** A reviewer that is to give a conclusion; the only one of a change has no ID, and several from before they were named are none. */
type Speaker = { id: string; dimension: string; isFailed: boolean }

function speakersOf(meta: Record<string, unknown>): Speaker[] {
  const all = [meta.reviewers, meta.dimension_reviewers]
    .flatMap(list => (Array.isArray(list) ? list : []))
    .filter(isRecord)
    .map(one => one as Record<string, unknown>)
    .map(one => ({ id: str(one.id), dimension: str(one.dimension), isFailed: one.failed === true }))
  return all.length === 0 && meta.mode !== 'deep' ? [{ id: '', dimension: '', isFailed: false }] : all
}

const WORDS: Readonly<Record<string, string>> = { ready: 'ready', ready_after: 'ready after', not_yet: 'not yet' }

const byId = (a: { id: string }, b: { id: string }): number => a.id.localeCompare(b.id, 'en', { numeric: true })

/**
 * What the reviewers concluded together, and why. The program has the same rule
 * in `conclusion.rs`, and both are held to the cases in `conclusions.json`: the
 * last word of each counts, then the strictest; a high finding nobody named is
 * added; and where one is missing there is none for the whole.
 */
function concluded(speakers: Speaker[], findings: FindingView[], text: string): { conclusion: string; reasons: string[] } {
  const { records, damaged } = readLines(text)
  // The one that cannot be read may say otherwise than those that can.
  if (damaged > 0 || records.some(one => WORDS[str(one.says)] === undefined)) {
    return { conclusion: 'conclusions.jsonl could not be read', reasons: [] }
  }
  const lastOf = (id: string) => records.filter(one => str(one.reviewer) === id).at(-1)
  const given = speakers.flatMap(({ id, isFailed }) => {
    const last = isFailed ? undefined : lastOf(id)
    return last === undefined ? [] : [{ id, says: str(last.says), after: strings(last.after), why: str(last.why) }]
  })
  const missing = speakers.filter(({ id }) => !given.some(one => one.id === id))
  const reasons = given.map(({ id, says, after, why }) =>
    speakers.length === 1 ? why : `${id}: ${[WORDS[says], after.join(', ')].filter(word => word !== '').join(' ')}. ${why}`,
  )
  if (missing.some(({ id }) => id !== '')) {
    const who = missing.map(({ id, isFailed }) => `${id} ${isFailed ? 'did not finish' : 'gave none'}`)
    return { conclusion: `No conclusion for the whole: ${who.join(', ')}`, reasons }
  }
  if (missing.length > 0) return { conclusion: 'No conclusion: the reviewer gave none', reasons }
  if (given.some(({ says }) => says === 'not_yet')) return { conclusion: 'Not yet', reasons }
  // One that turns out to be older stays, until whoever named it concludes again.
  const named = given.flatMap(({ after }) => after)
  const known = findings.filter(f => named.includes(f.id) || (f.severity === 'high' && f.status !== 'invalid' && !f.isOlder))
  // One whose line somebody took away; to pass over it would say ready.
  const gone = [...new Set(named)].filter(id => !known.some(f => f.id === id)).map(id => ({ id, status: 'missing' }))
  const after = [...known, ...gone].sort(byId)
  if (after.length === 0) return { conclusion: 'Ready', reasons }
  return { conclusion: `Ready after ${after.map(f => `${f.id} (${f.status})`).join(', ')}`, reasons }
}

const KINDS: Readonly<Record<string, string>> = {
  left_out: 'left out',
  could_not_run: 'could not be run',
  taken_on_trust: 'taken on trust',
}

/** What nobody checked: the dimensions whose reviewer failed, and what the others say of themselves. */
function unchecked(speakers: Speaker[], text: string, followed: string): GapView[] {
  // The last word on each counts.
  const done = new Map(readLines(followed).records.map(one => [str(one.gap), str(one.resolution)]))
  const { records, places, damaged } = readLines(text)
  // A gap is known by its place, as in the program.
  const named = records.map((one, at) => ({ ...one, id: `N${places[at]}` }) as Record<string, unknown>)
  const known = named.filter(one => typeof one.what === 'string' && KINDS[str(one.kind)] !== undefined)
  return [
    ...speakers
      .filter(({ dimension, isFailed }) => dimension !== '' && isFailed)
      .map(({ id, dimension }) => ({ what: dimension, why: `its reviewer (${id}) did not finish` })),
    ...known.map(one => ({
      what: `${str(one.id)} ${str(one.what)}`,
      why: `${KINDS[str(one.kind)]}: ${str(one.why)}`,
      ...(done.has(str(one.id)) ? { followedUp: done.get(str(one.id)) } : {}),
    })),
    ...(damaged > 0 || known.length < records.length ? [{ what: 'not_checked.jsonl', why: 'could not be read in part' }] : []),
  ]
}

/** What reviewed, such as `opus at high effort · plan · started by a session`. */
function reviewerOf(meta: Record<string, unknown>): string {
  const effort = str(meta.reviewer_effort)
  return [
    `${str(meta.reviewer_model)}${effort === '' ? '' : ` at ${effort} effort`}`,
    typeof meta.asked_as === 'string' ? `${str(meta.profile) || 'none'}, asked as ${meta.asked_as || 'none'}` : str(meta.profile),
    meta.started_by === 'session' ? 'started by a session' : '',
  ]
    .filter(text => text !== '')
    .join(' · ')
}

/** A finding's severity, with that of whoever acted on it where it is another. */
export const severityText = ({ severity, ownSeverity }: FindingView): string =>
  ownSeverity === '' || ownSeverity === severity ? severity : `${severity}, rated ${ownSeverity} since`

/**
 * Build the view of a run from the text of `run.json`, `findings.jsonl` and
 * `checks.jsonl`, and what its reviewers said of the whole. `root` is the
 * repository root the finding paths are relative to.
 */
export function buildRun(
  runText: string,
  findingsText: string,
  checksText = '',
  root = '',
  said: Said = { gaps: null, conclusions: null },
): RunView {
  const meta = JSON.parse(runText) as Record<string, unknown>
  const read = readLines(findingsText)
  const all = read.records.map(raw => toFinding(raw, meta.marks_verified === true && meta.state === 'complete')).filter((f): f is FindingView => f !== null)
  // Refuted findings (`invalid`) are not live: they stay out of every count.
  const findings = all
    .filter(f => f.status !== 'invalid')
    .sort(
      (a, b) =>
        Number(a.isOlder) - Number(b.isOlder) || SEVERITIES.indexOf(a.severity) - SEVERITIES.indexOf(b.severity) || byId(a, b),
    )
  const counts: Counts = { high: 0, medium: 0, low: 0 }
  for (const f of findings) if (!f.isOlder) counts[f.severity] += 1
  const speakers = speakersOf(meta)
  const { conclusion, reasons } =
    said.conclusions === null || meta.state !== 'complete' || speakers.length === 0 ? { conclusion: '', reasons: [] } : concluded(speakers, all, said.conclusions)
  return {
    runId: str(meta.run_id),
    state: str(meta.state, 'unknown'),
    closed: isRecord(meta.closed),
    review: str(meta.review),
    mode: str(meta.mode),
    variant: str(meta.variant),
    target: str(meta.target, 'change'),
    counts,
    older: findings.filter(f => f.isOlder).length,
    findings,
    unreadable: read.damaged + read.records.length - all.length,
    checks: readLines(checksText).records.length,
    reviewer: reviewerOf(meta),
    // The program compares and words it, when the run ends.
    movedOn: isRecord(meta.exact) ? str((meta.exact as Record<string, unknown>).moved_on) : '',
    conclusion,
    reasons,
    gaps: unchecked(speakers, said.gaps ?? '', said.followed ?? ''),
    root,
    codeRoot: root,
    folder: '',
    worktree: '',
    isWorktreeGone: false,
    cost: '',
    othersRunning: 0,
  }
}

/** The status-line text, e.g. `review: 3H 5M 2L · running`. */
export function statusText(run: RunView): string {
  const { high, medium, low } = run.counts
  return `review: ${high}H ${medium}M ${low}L · ${run.state}`
}

/** The status line's text for the runs at work: that of one, or all of them added up. */
export function runningText(runs: RunView[]): string | undefined {
  const [first] = runs
  if (first === undefined) return undefined
  if (runs.length === 1) return statusText(first)
  const sum = (severity: Severity) => runs.reduce((all, { counts }) => all + counts[severity], 0)
  return `${runs.length} reviews: ${sum('high')}H ${sum('medium')}M ${sum('low')}L · running`
}

/** Whether a run says of which worktree it is, as one does that is kept elsewhere. */
export const namesWorktree = (runText: string): boolean => str((JSON.parse(runText) as Record<string, unknown>).worktree) !== ''

/** What a run is of, for a repository whose worktrees share one place for their reviews. */
export type Of = { root: string; worktree: string; isWorktreeGone: boolean }

/**
 * What the run in `above` is of. Its `run.json` may come from anybody, so the
 * worktree it names counts only as one of `worktrees`, which git gave. The
 * program has the same rule, in `place.rs`.
 */
export function reviewedIn(runText: string, above: string, worktrees: string[]): Of {
  const meta = JSON.parse(runText) as Record<string, unknown>
  const named = str(meta.worktree)
  const isWorktreeGone = named !== '' && !worktrees.includes(named)
  const folder = (named === '' ? above : named).split('/').filter(part => part !== '').pop() ?? above
  const name = (str(meta.branch) || folder).replace(/\s+/g, ' ')
  return {
    root: named === '' || isWorktreeGone ? above : named,
    worktree: isWorktreeGone ? `${name} (removed)` : name,
    isWorktreeGone,
  }
}

/** Cut `text` to at most `width` cells, ending in an ellipsis when it was cut. */
export function clip(text: string, width: number): string {
  if (width < 2) return text.slice(0, Math.max(0, width))
  return text.length <= width ? text : `${text.slice(0, width - 1)}…`
}

/** The findings to list: all of them, or only those of one severity, as they are counted: less the older ones. */
export function filterFindings(findings: FindingView[], filter: Severity | null): FindingView[] {
  return filter === null ? findings : findings.filter(f => f.severity === filter && !f.isOlder)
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

/**
 * The main checkout of the linked worktree that `git rev-parse --git-dir
 * --git-common-dir` was run in; '' in the main checkout itself, and where there
 * is none. A bare repository can be kept in a folder named `.git` too, so
 * whoever asks has git say that it is a checkout. The program has the same
 * rule, in `place.rs`.
 */
export function mainCheckout(printed: string): string {
  const [own = '', common = ''] = printed.split(/\r?\n/).map(line => line.replace(/\\/g, '/'))
  return own !== common && /^(?:\/|[A-Za-z]:\/).*\/\.git$/.test(common) ? common.slice(0, -'/.git'.length) : ''
}

/**
 * The configuration files that may set `[path].build_folders`, most specific
 * first, so the first that sets it wins. They are the review skill's own
 * layers read in reverse: the repository's personal file, in a linked worktree
 * that of the main checkout `main` as well, its shared file, the person's `~/.claude/adversarial-review.toml`, then the defaults the
 * plugin ships beside the skill. `home` is undefined where it is not
 * known, and the person's file is then skipped; `main` is '' where there is
 * no other checkout to go by.
 *
 * @example
 * configFiles('/r', '/u', '/p')
 * // ['/r/.claude/adversarial-review.local.toml', '/r/.claude/adversarial-review.toml',
 * //  '/u/.claude/adversarial-review.toml', '/p/skills/adversarial-review/config.toml']
 */
export function configFiles(root: string, home: string | undefined, pluginRoot: string, main = ''): string[] {
  return [
    `${root}/.claude/adversarial-review.local.toml`,
    ...(main === '' ? [] : [`${main}/.claude/adversarial-review.local.toml`]),
    `${root}/.claude/adversarial-review.toml`,
    ...(home === undefined ? [] : [`${home}/.claude/adversarial-review.toml`]),
    `${pluginRoot}/skills/adversarial-review/config.toml`,
  ]
}

/** The cited `line` (1-based) in `text` with up to `radius` lines each side, or null when out of range. */
export function excerpt(
  text: string,
  line: number,
  radius = 6,
): Pick<Excerpt, 'before' | 'cited' | 'after' | 'startLine'> | null {
  const lines = text.split(/\r?\n/)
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
export function describeRun(id: string, runText: string, findingsText: string, worktree = ''): RunChoice {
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
  return { id, when: runWhen(id), standing, text: asked ?? '', worktree }
}

/** A chooser row for `run`, cut to `width` cells with the goal or scope giving way first. */
export function choiceLabel(run: RunChoice, width: number, current: boolean): string {
  const mark = current ? ' ◂' : ''
  const of = run.worktree === '' ? '' : ` · ${clip(run.worktree, 24)}`
  const head = `${run.when}${of} · ${run.standing}`
  const room = width - head.length - mark.length - 3
  const text = run.text === '' || room < 4 ? '' : ` · ${clip(run.text, room)}`
  return clip(`${head}${text}${mark}`, width)
}

/** Whether a run's ID is one the review gave, and no path: it is read from a file that agents write. */
export const isRunId = (id: string): boolean => /^\d{8}T\d{6}Z-[A-Za-z0-9]+$/.test(id)

// How long nothing in a run may change before nobody can be at work on it, and
// the same where its reviewer has a copy to build in, which shows nothing there.
const QUIET_MINUTES = 10
const QUIET_BUILDING_MINUTES = 45

/** How many minutes a run's reviewer may be silent, by its `run.json`; the program has the same rule. */
export function quietMinutes(runText: string): number {
  const run = JSON.parse(runText) as { exact?: unknown; building?: unknown }
  return typeof run.exact === 'object' && run.exact !== null && run.building !== 'none' ? QUIET_BUILDING_MINUTES : QUIET_MINUTES
}
