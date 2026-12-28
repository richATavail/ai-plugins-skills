/**
 * What a session costs where Claude is billed by use. Pure, so that it can be
 * tested without a session.
 */

/** What Claude Code tells of a cost, as far as it is used here. */
export type Priced = { usd: number; hasUnknownPrice?: true }

/** What the program is told of the session's cost. */
export type CostTold = { usd: number; since: number; run: number; is_unsure: boolean }

/** The one limit that a company's gateway sets, and no subscription. */
const SPENDING = 'spend_limit'

/**
 * Follows a session's cost, and knows whether anybody pays it. With a
 * subscription Claude Code gives an amount too, that is no charge. It also
 * names the subscription's limits, but only from the first answer on: a
 * session that is resumed has its old amount before that. So an amount counts
 * once it grows and no such limit is named.
 */
export class Meter {
  #first: { usd: number; run: number } | undefined
  #isBilled = false

  /** Takes a reading. Gives what to tell of it, or undefined where nothing is billed. */
  read(cost: Priced | undefined, limits: readonly { kind: string }[], now: number): CostTold | undefined {
    if (cost === undefined) return undefined
    this.#first ??= { usd: cost.usd, run: now }
    // Its total may begin anew under way.
    if (cost.usd < this.#first.usd) this.#first = { usd: 0, run: now }
    if (limits.some(({ kind }) => kind !== SPENDING)) this.#isBilled = false
    else if (cost.usd > this.#first.usd) this.#isBilled = true

    return this.#isBilled ? { usd: cost.usd, since: this.#first.usd, run: this.#first.run, is_unsure: cost.hasUnknownPrice === true } : undefined
  }

  /** Whether the last reading was of something that is billed. */
  get isBilled(): boolean {
    return this.#isBilled
  }
}
