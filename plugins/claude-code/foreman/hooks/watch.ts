/**
 * What Claude Code's own list of agents tells: which are there, which gave a
 * sign of life, and which ended without a report. Pure, so that it can be
 * tested without a session.
 */

/** An agent as the host lists it, as far as it is used here. */
export type Listed = { id: string; description: string; cost?: { usd: number }; model?: string; parentId?: string; cwd: string; tokenCount: number; contextWindowSize?: number; status: string; taskStatus: string }

/** How full an agent's context is. */
export type Size = { id: string; tokens: number; window: number }

/** What the program is told of an agent. */
export type Told =
  | { what: 'began'; id: string; title: string; task: string; model?: string; parent?: string; folder?: string; kind?: string; reserve?: number; window?: number; is_there?: boolean; has_left?: boolean }
  | { what: 'seen'; ids: string[] }
  | { what: 'sizes'; sizes: Size[] }
  | { what: 'costs'; costs: { id: string; usd: number }[] }
  | { what: 'compacted'; id: string; before?: number }
  | { what: 'woke'; id: string }
  | { what: 'waits'; id: string }
  | { what: 'left'; id: string; is_running: boolean }
  | { what: 'ended'; id: string; how: string; has_reported: boolean; report?: string }
  | { what: 'transcript'; id: string; path: string }

/** What is remembered of an agent between two looks. */
type Known = {
  tokens: number
  // The size that the program knows; undefined where it forgot it, as after a compaction.
  toldTokens: number | undefined
  // The size of before a compaction, for as long as Claude Code still gives it.
  staleTokens?: number | undefined
  toldAt: number
  isOver: boolean
  isSettled: boolean
  hasLeft: boolean
  quiet: number
}

/** By how many tokens an agent's context has to change before a look passes that on: each time starts the program. */
const SIZE_STEP = 5000

/** How often a sign of life is passed on at most. */
export const SEEN_EVERY_MS = 60_000

/** After how many looks an agent that works no longer counts as ended, though nothing told of it. Its report may come a little later than its end shows. */
const LOOKS_TO_END = 3

/** The one report that says only that an agent waits: Claude Code's fixed words, and nothing of the agent's own. */
const EMPTY_WAIT = /^This agent has not reported yet: it is waiting on its own background work and will deliver its report through SubagentHandback when that finishes\.\s*$/

export const isEmptyWait = (status: string, text: string): boolean => status === 'completed' && EMPTY_WAIT.test(text)

/** Whether an agent handed in while something that it started in the background still runs. */
export const hasLeft = ({ status, taskStatus }: Pick<Listed, 'status' | 'taskStatus'>): boolean => status === 'waiting' && taskStatus === 'completed'

/** What a session does: whether a turn of it runs, since when, since when that only waits, and what still ran when it stopped. */
export type Doing = { is_working: boolean; since: number; began?: number; waits_since?: number; runs?: { id: string; what: string }[] }

/** The most of what still runs that is passed on. */
const MOST_RUNS = 20

/** What still runs, by what it was started as. Agents are followed by themselves. */
export const runsOf = (tasks: readonly { id: string; type: string; description: string }[]): NonNullable<Doing['runs']> =>
  tasks.filter(({ type }) => type !== 'subagent').slice(0, MOST_RUNS).map(({ id, type, description }) => ({ id, what: description.trim() || type }))

/** Follows a session's agents from look to look. */
export class Watch {
  #known = new Map<string, Known>()
  #costs = new Map<string, number>()

  /** Whether an agent is followed. */
  knows(id: string): boolean {
    return this.#known.has(id)
  }

  /** An agent began, or was woken again. */
  began(id: string, now: number): void {
    const before = this.#known.get(id)
    this.#known.set(id, { tokens: before?.tokens ?? 0, toldTokens: before === undefined ? 0 : before.toldTokens, staleTokens: before?.staleTokens, toldAt: now, isOver: false, isSettled: false, hasLeft: false, quiet: 0 })
  }

  /** An agent ended, as the program was told already. */
  ended(id: string): void {
    const known = this.#known.get(id)
    if (known !== undefined) Object.assign(known, { isOver: true, isSettled: false })
  }

  /** An agent had handed in before anybody followed it, and something of its still runs. */
  hadLeft(id: string, now: number): void {
    this.began(id, now)
    this.ended(id)
    Object.assign(this.#known.get(id) as Known, { hasLeft: true })
  }

  /** An agent was compacted, and had this size before. Claude Code may give that one until the agent's next answer. */
  compacted(id: string, before: number | undefined): void {
    const known = this.#known.get(id)
    if (known !== undefined) Object.assign(known, { toldTokens: undefined, staleTokens: before ?? known.tokens })
  }

  /** Whether an agent's size is still that of before its compaction. */
  #isStale(known: Known, tokenCount: number): boolean {
    if (tokenCount !== known.staleTokens) known.staleTokens = undefined

    return known.staleTokens !== undefined
  }

  /** How full the followed agents are as they stand now, for a page that says so: also what the program was told already. A count of 0 is none: Claude Code has not counted anything yet. Notes nothing as told, since it does not go into the record. */
  sizes(listed: readonly Listed[]): Size[] {
    return listed.flatMap(({ id, tokenCount, contextWindowSize: window }) => {
      const known = this.#known.get(id)

      return known === undefined || window === undefined || tokenCount === 0 || this.#isStale(known, tokenCount) ? [] : [{ id, tokens: tokenCount, window }]
    })
  }

  /** An agent's size as it stands now, however little it changed, for its end: the record keeps that one. */
  size({ id, tokenCount, contextWindowSize }: Listed): Told[] {
    const known = this.#known.get(id)
    if (known === undefined || contextWindowSize === undefined || this.#isStale(known, tokenCount) || tokenCount === known.toldTokens) return []
    known.toldTokens = tokenCount

    return [{ what: 'sizes', sizes: [{ id, tokens: tokenCount, window: contextWindowSize }] }]
  }

  /** What the followed agents have cost, where that changed. One that ended may still have its last request counted. */
  costs(listed: readonly Listed[]): Told[] {
    const costs = listed.flatMap(({ id, cost }) => (cost === undefined || !this.#known.has(id) || this.#costs.get(id) === cost.usd ? [] : [{ id, usd: cost.usd }]))
    for (const { id, usd } of costs) this.#costs.set(id, usd)

    return costs.length === 0 ? [] : [{ what: 'costs', costs }]
  }

  /** What is new since the last look. An agent acts when it uses tokens. */
  look(listed: readonly Listed[], now: number): Told[] {
    const seen: string[] = []
    const told: Told[] = []
    const sizes: Size[] = []
    for (const { id, tokenCount, contextWindowSize: window, status, taskStatus } of listed) {
      const known = this.#known.get(id)
      if (known === undefined) continue
      const isActive = tokenCount !== known.tokens
      // One that was woken may end without a word: Claude Code takes only one report of an agent.
      known.quiet = taskStatus === 'completed' && status === 'completed' && !isActive ? known.quiet + 1 : 0
      known.tokens = tokenCount
      const isOver = taskStatus === 'killed' || taskStatus === 'failed'
      const step = known.toldTokens === undefined ? Infinity : Math.abs(tokenCount - known.toldTokens)
      if (window !== undefined && !this.#isStale(known, tokenCount) && step > 0 && (isOver || step >= SIZE_STEP)) {
        known.toldTokens = tokenCount
        sizes.push({ id, tokens: tokenCount, window })
      }
      if (known.isOver) {
        // What it used up to its end may be told only after that. More since then is new work.
        if (isActive && known.isSettled && taskStatus === 'running') {
          Object.assign(known, { isOver: false, toldAt: now, hasLeft: false })
          told.push({ what: 'woke', id })
        } else if (hasLeft({ status, taskStatus }) !== known.hasLeft) {
          known.hasLeft = !known.hasLeft
          told.push({ what: 'left', id, is_running: known.hasLeft })
        }
        known.isSettled = true
        continue
      }
      if (isActive && taskStatus === 'running') {
        if (now - known.toldAt >= SEEN_EVERY_MS) {
          known.toldAt = now
          seen.push(id)
        }
      }
      // One that was stopped hands in nothing.
      if (isOver) {
        known.isOver = true
        told.push({ what: 'ended', id, how: taskStatus === 'killed' ? 'stopped' : 'failed', has_reported: false })
      } else if (known.quiet >= LOOKS_TO_END) {
        Object.assign(known, { isOver: true, isSettled: true, quiet: 0 })
        told.push({ what: 'ended', id, how: 'completed', has_reported: false })
      }
    }
    const isListed = new Set(listed.map(({ id }) => id))
    for (const [id, known] of this.#known) {
      if (known.isOver || isListed.has(id)) continue
      known.quiet += 1
      if (known.quiet < LOOKS_TO_END) continue
      Object.assign(known, { isOver: true, isSettled: true, quiet: 0 })
      told.push({ what: 'ended', id, how: 'gone', has_reported: false })
    }

    if (seen.length > 0) told.unshift({ what: 'seen', ids: seen })
    // First, so that an end is told with the size it had.
    if (sizes.length > 0) told.unshift({ what: 'sizes', sizes })

    return told
  }
}
