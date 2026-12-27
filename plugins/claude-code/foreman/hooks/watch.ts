/**
 * What Claude Code's own list of agents tells: which are there, which gave a
 * sign of life, and which ended without a report. Pure, so that it can be
 * tested without a session.
 */

/** An agent as the host lists it, as far as it is used here. */
export type Listed = { id: string; description: string; model?: string; parentId?: string; cwd: string; tokenCount: number; taskStatus: string }

/** What the program is told of an agent. */
export type Told =
  | { what: 'began'; id: string; title: string; task: string; model?: string; parent?: string; folder?: string }
  | { what: 'seen'; ids: string[] }
  | { what: 'woke'; id: string }
  | { what: 'waits'; id: string }
  | { what: 'ended'; id: string; how: string; has_reported: boolean }
  | { what: 'transcript'; id: string; path: string }

/** What is remembered of an agent between two looks. */
type Known = { tokens: number; toldAt: number; isOver: boolean; isSettled: boolean }

/** How often a sign of life is passed on at most. */
export const SEEN_EVERY_MS = 60_000

/** The one report that says only that an agent waits: Claude Code's fixed words, and nothing of the agent's own. */
const EMPTY_WAIT = /^This agent has not reported yet: it is waiting on its own background work and will deliver its report through SubagentHandback when that finishes\.\s*$/

export const isEmptyWait = (status: string, text: string): boolean => status === 'completed' && EMPTY_WAIT.test(text)

/** Follows a session's agents from look to look. */
export class Watch {
  #known = new Map<string, Known>()

  /** An agent began, or was woken again. */
  began(id: string, now: number): void {
    this.#known.set(id, { tokens: this.#known.get(id)?.tokens ?? 0, toldAt: now, isOver: false, isSettled: false })
  }

  /** An agent ended, as the program was told already. */
  ended(id: string): void {
    const known = this.#known.get(id)
    if (known !== undefined) Object.assign(known, { isOver: true, isSettled: false })
  }

  /** What is new since the last look. An agent acts when it uses tokens. */
  look(listed: readonly Listed[], now: number): Told[] {
    const seen: string[] = []
    const told: Told[] = []
    for (const { id, tokenCount, taskStatus } of listed) {
      const known = this.#known.get(id)
      if (known === undefined) continue
      const isActive = tokenCount !== known.tokens
      known.tokens = tokenCount
      if (known.isOver) {
        // What it used up to its end may be told only after that. More since then is new work.
        if (isActive && known.isSettled && taskStatus === 'running') {
          Object.assign(known, { isOver: false, toldAt: now })
          told.push({ what: 'woke', id })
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
      if (taskStatus === 'killed' || taskStatus === 'failed') {
        known.isOver = true
        told.push({ what: 'ended', id, how: taskStatus === 'killed' ? 'stopped' : 'failed', has_reported: false })
      }
    }

    return seen.length > 0 ? [{ what: 'seen', ids: seen }, ...told] : told
  }
}
