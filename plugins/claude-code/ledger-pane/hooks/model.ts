/**
 * What the pane shows and what Claude is told, computed from the items:
 * grouping, ordering, row labels, and the texts composed for the model.
 * Pure, so `model.test.ts` covers it without a session.
 */
import type { DecisionItem, Item, ItemKey } from '../types'
import type { Note } from './store'

/** Whether an item belongs in the outstanding group: an open decision, or a bead not closed or gone. */
export const isOutstanding = (item: Item): boolean =>
  item.kind === 'decision' ? item.status === 'open' : item.status !== 'closed' && item.status !== 'gone'

/** Whether two keys name the same item. */
export const isSameKey = (a: ItemKey | null, b: ItemKey | null): boolean =>
  a !== null && b !== null && a.project === b.project && a.id === b.id

/** What the pane is asked to show. */
export type ViewOptions = {
  project: string | null
  isShowingSettled: boolean
  isShowingAllProjects: boolean
}

/** The pane's two groups, each in the order drawn. */
export type View = { outstanding: Item[]; settled: Item[] }

/**
 * Groups the items for the pane. Outstanding decisions come before
 * outstanding beads, since a decision waits on the person and a bead on
 * work; within each kind the newest comes first, the order `load` reads
 * them in. The settled group is empty unless asked for.
 */
export const viewOf = (items: readonly Item[], options: ViewOptions): View => {
  const shown = items.filter(item => options.isShowingAllProjects || item.project === options.project)
  const outstanding = shown.filter(isOutstanding)

  return {
    outstanding: [...outstanding.filter(item => item.kind === 'decision'), ...outstanding.filter(item => item.kind === 'bead')],
    settled: options.isShowingSettled ? shown.filter(item => !isOutstanding(item)) : [],
  }
}

/** How many settled items the folded group stands for. */
export const settledCount = (items: readonly Item[], options: ViewOptions): number =>
  items.filter(item => (options.isShowingAllProjects || item.project === options.project) && !isOutstanding(item)).length

/** A project's folder name, for rows drawn from every project. */
export const projectName = (root: string): string => root.slice(root.lastIndexOf('/') + 1) || root

/** Shortens text to `width` characters, ending a cut one with an ellipsis. */
export const clip = (text: string, width: number): string =>
  text.length <= width ? text : `${text.slice(0, Math.max(0, width - 1))}…`

/**
 * One row's label: a mark for its kind and standing, the ID, the title,
 * the bead's status when it is not plain `open`, `↩` for an item carried
 * over from an earlier session, and the project when rows from every
 * project are shown. For example `? D-7KQ2 Which store?` for an open
 * decision, `● ws-a1 Fix the parser [in_progress] ↩` for a bead.
 */
export const rowLabel = (item: Item, isShowingProject: boolean, isCarried: boolean, width: number): string => {
  const mark = item.kind === 'decision' ? decisionMark(item) : isOutstanding(item) ? '●' : '○'
  const status = item.kind === 'bead' && item.status !== 'open' ? ` [${item.status}]` : ''
  const where = isShowingProject ? `${projectName(item.project)}: ` : ''
  const carried = isCarried ? ' ↩' : ''

  return clip(`${mark} ${where}${item.id} ${item.title}${status}${carried}`, width)
}

/** `?` waiting on the person, `✓` resolved, `✗` dropped. */
const decisionMark = (item: DecisionItem): string =>
  item.status === 'open' ? '?' : item.status === 'resolved' ? '✓' : '✗'

/** Whether an item was first recorded in an earlier session than this one. */
export const isCarriedOver = (item: Item, sessionId: string): boolean => item.sessionId !== sessionId

/**
 * The context attached to the person's next prompt telling Claude what
 * they changed in the pane, so it does not act on a list that has moved
 * on; null when there is nothing to tell.
 */
export const noteText = (notes: readonly Note[]): string | null => {
  if (notes.length === 0) return null
  const lines = notes.map(note => {
    const what = `${note.itemId} (${note.title})`
    switch (note.action) {
      case 'resolved':
        return note.detail === null ? `resolved ${what}` : `resolved ${what}: ${note.detail}`
      case 'dropped':
        return `dropped ${what}`
      case 'reopened':
        return `reopened ${what}`
      case 'promoted':
        return `promoted ${what} to bead ${note.detail ?? ''}`.trimEnd()
      case 'untracked':
        return `stopped tracking ${what}`
      default:
        return `${note.action} ${what}`
    }
  })

  return ['Since your last turn, the person changed the decision ledger:', ...lines.map(line => `- ${line}`)].join('\n')
}

/** The system prompt's section, telling Claude when to record decisions. */
export const PROMPT_SECTION = [
  'Decision ledger: the person tracks open decisions in a pane.',
  'When you ask the person to choose between options in prose, call mcp__ledger-pane__record_decision',
  'with action "open" (a short title and the options) before asking, and with "resolve" (or "drop")',
  'once they answer. Questions asked through AskUserQuestion are recorded on their own; do not record',
  'them again. Call it with action "list" to see the open decisions, for example after compaction.',
].join(' ')

/** The `record_decision` tool's input schema, as the model reads it. */
export const TOOL_SCHEMA = {
  type: 'object',
  properties: {
    action: { type: 'string', enum: ['open', 'resolve', 'drop', 'list'] },
    title: { type: 'string', description: 'open: the decision, in a short line' },
    options: { type: 'array', items: { type: 'string' }, description: 'open: the choices offered, if any' },
    id: { type: 'string', description: 'resolve, drop: the decision ID that open returned (D-XXXX)' },
    resolution: { type: 'string', description: 'resolve: what the person decided' },
    reason: { type: 'string', description: 'drop: why the decision no longer applies' },
  },
  required: ['action'],
} as const

/** One call of the `record_decision` tool, checked. */
export type ToolRequest =
  | { action: 'open'; title: string; options: string[] }
  | { action: 'resolve'; id: string; resolution: string }
  | { action: 'drop'; id: string; reason: string | null }
  | { action: 'list' }

/**
 * Checks the tool's input, which the model wrote: a request, or the
 * sentence to refuse it with.
 */
export const toolRequest = (input: Readonly<Record<string, unknown>>): ToolRequest | { refusal: string } => {
  const text = (key: string): string | null => {
    const value = input[key]
    return typeof value === 'string' && value.trim() !== '' ? value.trim() : null
  }
  switch (input.action) {
    case 'open': {
      const title = text('title')
      const options = Array.isArray(input.options) ? input.options.filter((o): o is string => typeof o === 'string') : []
      return title === null ? { refusal: 'open needs a title.' } : { action: 'open', title, options }
    }
    case 'resolve': {
      const id = text('id')
      const resolution = text('resolution')
      return id === null || resolution === null
        ? { refusal: 'resolve needs the decision id and a resolution.' }
        : { action: 'resolve', id, resolution }
    }
    case 'drop': {
      const id = text('id')
      return id === null ? { refusal: 'drop needs the decision id.' } : { action: 'drop', id, reason: text('reason') }
    }
    case 'list':
      return { action: 'list' }
    default:
      return { refusal: 'action must be one of open, resolve, drop, list.' }
  }
}

/** The tool's answer to `list`: the project's open decisions, one per line. */
export const decisionList = (items: readonly Item[], project: string): string => {
  const open = items.filter(
    (item): item is DecisionItem => item.kind === 'decision' && item.project === project && item.status === 'open',
  )
  if (open.length === 0) return 'No open decisions.'

  return open
    .map(item => `${item.id}: ${item.title}${item.options.length > 0 ? ` (options: ${item.options.join('; ')})` : ''}`)
    .join('\n')
}

/** The description of the bead a decision is promoted to: its options and its resolution. */
export const promotionDescription = (item: DecisionItem): string =>
  [
    item.options.length > 0 ? `Options considered:\n${item.options.map(option => `- ${option}`).join('\n')}` : '',
    item.resolution === null ? '' : `Decided: ${item.resolution}`,
    `Recorded in the session ledger as ${item.id}.`,
  ]
    .filter(Boolean)
    .join('\n\n')
