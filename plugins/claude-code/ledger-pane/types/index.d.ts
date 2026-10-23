/** Where an item was first recorded. */
export type Source =
  // A `bd` command the session ran.
  | 'shell'
  // A question put to the person through the AskUserQuestion dialog.
  | 'question'
  // Claude, through the `record_decision` tool.
  | 'tool'
  // The person, from the pane.
  | 'pane'

/** What every item carries, whichever kind it is. */
export type ItemCommon = {
  // The project's root: the repository root, else the session's root.
  project: string
  // `D-` and four base32 characters for a decision; the bead's own ID.
  id: string
  title: string
  source: Source
  // The session that first recorded it; a different one reads as carried over.
  sessionId: string
  // ISO 8601, UTC.
  createdAt: string
  updatedAt: string
  // When it left the outstanding group; null while it is outstanding.
  settledAt: string | null
}

/** A decision's standing: waiting on the person, answered, or abandoned. */
export type DecisionStatus = 'open' | 'resolved' | 'dropped'

/** A decision: the ledger is where its truth lives. */
export type DecisionItem = ItemCommon & {
  kind: 'decision'
  status: DecisionStatus
  // The choices offered, in the order offered; empty when none were.
  options: string[]
  // The answer once resolved, or the reason once dropped; either may be
  // null when none was given.
  resolution: string | null
  // The bead it was promoted to with `bd create --type=decision`.
  promotedTo: string | null
}

/**
 * A bead: `bd` holds its truth, the ledger a cached title and status. The
 * status is `bd`'s own word (`open`, `in_progress`, `closed`, …), or `gone`
 * for a bead `bd` no longer finds.
 */
export type BeadItem = ItemCommon & {
  kind: 'bead'
  status: string
}

export type Item = DecisionItem | BeadItem

/** Names one item: an ID is unique within its project only. */
export type ItemKey = { project: string; id: string }

declare module 'claude-code' {
  interface PluginState {
    'ledger-pane': {
      // Every project's items, as last read from the database.
      items: Item[]
      // This session's project root; null until the session has started.
      project: string | null
      // Why the database cannot be used, shown in the pane; null when it can.
      error: string | null
      // The row the actions apply to.
      selected: ItemKey | null
      isShowingSettled: boolean
      isShowingAllProjects: boolean
      // The selected decision whose resolution is being typed.
      resolving: ItemKey | null
      // The selected decision awaiting a y or x before it is promoted.
      promoting: ItemKey | null
    }
  }
}
