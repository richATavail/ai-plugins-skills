/**
 * What the pane's rows say and what Claude is told, computed from the
 * items: row labels, ledger session names, the texts composed for the
 * model, and the checking of the tool's input. Pure, so `model.test.ts`
 * covers it without a session. Which rows a tier shows is `tiers.ts`'s.
 */
import type { DecisionItem, Item, ItemKey, LedgerSession, SessionKey, Topic } from '../types'
import { CHOOSE_LATER, NO_TOPIC, TOPIC_HEADER, TOPIC_QUESTION } from './capture'
import type { Note } from './store'

/** Whether an item belongs in the outstanding group: an open decision, or a bead not closed or gone. */
export const isOutstanding = (item: Item): boolean =>
  item.kind === 'decision' ? item.status === 'open' : item.status !== 'closed' && item.status !== 'gone'

/** A project's folder name, for rows drawn from every project. */
export const projectName = (root: string): string => root.slice(root.lastIndexOf('/') + 1) || root

/**
 * The words every answer the pane sends Claude opens with, before the
 * decision's ID and place ({@link answerText}). The system prompt's section
 * names them so Claude knows such a prompt for the person answering, and
 * {@link draftedReply} knows a reply the person drafted by them.
 */
export const ANSWER_LEAD = 'From the ledger pane: answering'

/** Shortens text to `width` characters, ending a cut one with an ellipsis. */
export const clip = (text: string, width: number): string =>
  text.length <= width ? text : `${text.slice(0, Math.max(0, width - 1))}…`

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']

/** The local day of an ISO 8601 time, as a ledger session's name begins: `Oct 25`. */
export const dayLabel = (iso: string): string => {
  const at = new Date(iso)
  return `${MONTHS[at.getMonth()] ?? '?'} ${at.getDate()}`
}

/**
 * How many characters of its text a name made by {@link namedAfter}
 * keeps: a name is a label, and a pasted page must still make one rather
 * than a document. The pane wraps a long name rather than cutting it.
 */
const NAME_LENGTH = 120

/**
 * A name for a ledger session the plugin makes for some text, the day it
 * was made and the text on one line: `Oct 26 · Which store?` for the
 * session an item is moved into. Text with no words leaves the day alone.
 */
export const namedAfter = (madeAt: string, text: string): string => {
  const words = text.replace(/\s+/g, ' ').trim()
  return words === '' ? dayLabel(madeAt) : `${dayLabel(madeAt)} · ${clip(words, NAME_LENGTH)}`
}

/**
 * One item's label: a mark for its kind and standing, the ID, the title,
 * the bead's status when it is not plain `open`, and `↩` for an item
 * recorded by another Claude Code session. For example `? D-7KQ2 Which
 * store?` for an open decision, `● ws-a1 Fix the parser [in_progress] ↩`
 * for a bead. Whole: the pane wraps a label wider than itself, so a long
 * title can be read where it is listed.
 */
export const rowLabel = (item: Item, isCarried: boolean): string => {
  const mark = item.kind === 'decision' ? decisionMark(item) : isOutstanding(item) ? '●' : '○'
  const status = item.kind === 'bead' && item.status !== 'open' ? ` [${item.status}]` : ''
  const carried = isCarried ? ' ↩' : ''

  return `${mark} ${item.id} ${item.title}${status}${carried}`
}

/** `?` waiting on the person, `✓` resolved, `✗` dropped. */
const decisionMark = (item: DecisionItem): string =>
  item.status === 'open' ? '?' : item.status === 'resolved' ? '✓' : '✗'

/** Whether an item was first recorded in another Claude Code session than this one. */
export const isCarriedOver = (item: Item, sessionId: string): boolean => item.sessionId !== sessionId

/**
 * The outstanding counts a tier row carries: `2 ? · 3 ●` for two open
 * decisions and three outstanding beads; empty when nothing is
 * outstanding.
 */
export const countLabel = (counts: { decisions: number; beads: number }): string =>
  [counts.decisions > 0 ? `${counts.decisions} ?` : '', counts.beads > 0 ? `${counts.beads} ●` : '']
    .filter(Boolean)
    .join(' · ')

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
      case 'created':
        return `created topic ${what}`
      case 'renamed':
        return `renamed ${note.itemId} to "${note.title}"`
      case 'attached':
        return note.detail === null
          ? `moved ledger session ${what} to Unsorted`
          : `attached ledger session ${what} to topic "${note.detail}"`
      case 'merged':
        return `merged topic ${what} into "${note.detail ?? ''}"`
      case 'archived':
        return `archived topic ${what}`
      case 'unarchived':
        return `unarchived topic ${what}`
      case 'continued':
        return `made this session continue ledger session ${what}`
      case 'cleared':
        return `cleared ${note.detail ?? 'tier'} ${what} from the ledger`
      case 'moved':
        return `moved ${what} to ledger session ${note.detail ?? ''}`.trimEnd()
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
  'once they answer. When the question or its options change before it is settled, call it with action',
  '"edit" (the id, and a new "title", new "options", or both) instead of dropping it and opening another;',
  'the new options replace the old list whole, and the decision keeps its id.',
  'Questions asked through AskUserQuestion are recorded on their own; do not record',
  'them again. Call it with action "list" to see the open decisions, for example after compaction;',
  'its "scope" is "topic" by default, or "session" or "project". Settle a decision as soon as it is',
  `settled. A prompt "${ANSWER_LEAD} D-XXXX in <project> › …" is the person answering`,
  'that decision: it stays open until you judge whether the answer settles it and resolve it if so;',
  'when its project is not this session\'s, pass the project as "project" to resolve or drop.',
  'You never attach, move or clear ledger sessions or topics; the person does that.',
].join(' ')

/** How many existing topics the topic question offers; the dialog takes four options at most. */
const OFFERED_TOPICS = 3

/**
 * The instruction that has Claude put the topic question, attached to the
 * first prompt of a session whose ledger session has no topic and has not
 * been asked. `topics` are the project's active topic names, most recently
 * used first.
 */
export const topicInstruction = (topics: readonly string[]): string => {
  const offered = topics.slice(0, OFFERED_TOPICS)
  const options = offered.length === 0 ? [NO_TOPIC, CHOOSE_LATER] : [...offered, NO_TOPIC]

  return [
    'Ledger topic: this session is not yet in a ledger topic.',
    'At the start of this reply, before other work, ask the person with AskUserQuestion,',
    `one question, header "${TOPIC_HEADER}", question exactly "${TOPIC_QUESTION}",`,
    `multiSelect false, and these option labels in this order: ${options.map(option => JSON.stringify(option)).join(', ')}.`,
    'Each option\'s description says what it does; the dialog\'s own "Other" lets the person type a new topic\'s name.',
    'The ledger acts on the answer itself: do not attach or create anything, and do not record the question.',
    'Ask it once; if the person dismisses it, carry on.',
  ].join(' ')
}

/** The `record_decision` tool's input schema, as the model reads it. */
export const TOOL_SCHEMA = {
  type: 'object',
  properties: {
    action: { type: 'string', enum: ['open', 'edit', 'resolve', 'drop', 'list'] },
    title: { type: 'string', description: 'open: the decision, in a short line; edit: its new wording' },
    options: {
      type: 'array',
      items: { type: 'string' },
      description: 'open: the choices offered, if any; edit: the new choices, which replace the old list whole ([] clears it)',
    },
    id: { type: 'string', description: 'edit, resolve, drop: the decision ID that open returned (D-XXXX)' },
    resolution: { type: 'string', description: 'resolve: what the person decided' },
    reason: { type: 'string', description: 'drop: why the decision no longer applies' },
    project: {
      type: 'string',
      description:
        "edit, resolve, drop: the decision's project when it is not this session's, by the name the ledger pane gives it (its folder's name) or its root path; omit for this project",
    },
    scope: {
      type: 'string',
      enum: ['session', 'topic', 'project'],
      description: 'list: this session only, its topic (the default), or the whole project',
    },
  },
  required: ['action'],
} as const

/** Which decisions `list` answers for. */
export type ListScope = 'session' | 'topic' | 'project'

/** One call of the `record_decision` tool, checked. */
export type ToolRequest =
  | { action: 'open'; title: string; options: string[] }
  // null leaves that part as it is; options, when given, replace the list whole.
  | { action: 'edit'; id: string; title: string | null; options: string[] | null; project: string | null }
  | { action: 'resolve'; id: string; resolution: string; project: string | null }
  | { action: 'drop'; id: string; reason: string | null; project: string | null }
  | { action: 'list'; scope: ListScope }

/**
 * Checks the tool's input, which the model wrote: a request, or the
 * sentence to refuse it with.
 */
export const toolRequest = (input: Readonly<Record<string, unknown>>): ToolRequest | { refusal: string } => {
  const text = (key: string): string | null => {
    const value = input[key]
    return typeof value === 'string' && value.trim() !== '' ? value.trim() : null
  }
  const options = (): string[] | null =>
    Array.isArray(input.options) ? input.options.filter((o): o is string => typeof o === 'string') : null
  switch (input.action) {
    case 'open': {
      const title = text('title')
      return title === null ? { refusal: 'open needs a title.' } : { action: 'open', title, options: options() ?? [] }
    }
    case 'edit': {
      const id = text('id')
      const title = text('title')
      const replaced = options()
      if (id === null) return { refusal: 'edit needs the decision id.' }
      return title === null && replaced === null
        ? { refusal: 'edit needs a new title, new options, or both.' }
        : { action: 'edit', id, title, options: replaced, project: text('project') }
    }
    case 'resolve': {
      const id = text('id')
      const resolution = text('resolution')
      return id === null || resolution === null
        ? { refusal: 'resolve needs the decision id and a resolution.' }
        : { action: 'resolve', id, resolution, project: text('project') }
    }
    case 'drop': {
      const id = text('id')
      return id === null ? { refusal: 'drop needs the decision id.' } : { action: 'drop', id, reason: text('reason'), project: text('project') }
    }
    case 'list': {
      const scope = text('scope') ?? 'topic'
      return scope === 'session' || scope === 'topic' || scope === 'project'
        ? { action: 'list', scope }
        : { refusal: 'scope must be one of session, topic, project.' }
    }
    default:
      return { refusal: 'action must be one of open, resolve, drop, list.' }
  }
}

/**
 * The ledger project a `record_decision` call's `project` names, among
 * `roots`, the ledger's projects: a root as written, or the name the pane
 * shows for one, its last folder ({@link projectName}). A name two
 * projects share names neither, and the refusal lists their roots so the
 * call can be made again by root.
 */
export const projectNamed = (given: string, roots: readonly string[]): { root: string } | { refusal: string } => {
  if (roots.includes(given)) return { root: given }
  const [only, ...others] = roots.filter(root => projectName(root) === given)
  if (only === undefined) return { refusal: `No project ${given} in the ledger.` }
  if (others.length === 0) return { root: only }

  return { refusal: `More than one project is named ${given}: ${[only, ...others].join(', ')}. Give its root instead.` }
}

/**
 * The tool's answer to `list`: the open decisions in `scope`, one per
 * line, each naming its ledger session when that is not `current`. The
 * topic scope of a session in no topic is the session alone.
 */
export const decisionList = (
  items: readonly Item[],
  sessions: readonly LedgerSession[],
  current: SessionKey,
  scope: ListScope,
): string => {
  const here = sessions.filter(session => session.project === current.project)
  const topic = here.find(session => session.id === current.session)?.topic ?? null
  const inScope = (item: Item): boolean => {
    if (scope === 'project') return true
    if (scope === 'session' || topic === null) return item.ledgerSession === current.session
    return here.some(session => session.id === item.ledgerSession && session.topic === topic)
  }
  const open = items.filter(
    (item): item is DecisionItem =>
      item.kind === 'decision' && item.project === current.project && item.status === 'open' && inScope(item),
  )
  if (open.length === 0) return 'No open decisions.'

  return open
    .map(item => {
      const options = item.options.length > 0 ? ` (options: ${item.options.join('; ')})` : ''
      const session = here.find(one => one.id === item.ledgerSession)
      const where = item.ledgerSession === current.session ? '' : ` [${item.ledgerSession} ${JSON.stringify(session?.name ?? '')}]`
      return `${item.id}: ${item.title}${options}${where}`
    })
    .join('\n')
}

/**
 * A decision's detail, as expanded beneath its row: the options offered,
 * how it was settled, where and when it was raised, and when Claude last
 * edited it, if it did.
 *
 * ```
 * Options: SQLite; JSON
 * Resolved: SQLite
 * Raised in S-3PZ8 "Oct 22 · migrate the schema" by Claude Code session 1f0e…, Oct 22
 * Edited by Claude, Oct 23
 * Promoted to ws-k2
 * ```
 */
export const decisionDetail = (item: DecisionItem, sessions: readonly LedgerSession[]): string => {
  const session = sessions.find(one => one.project === item.project && one.id === item.ledgerSession)
  const settled =
    item.status === 'open'
      ? 'Open'
      : `${item.status === 'resolved' ? 'Resolved' : 'Dropped'}${item.resolution === null ? '' : `: ${item.resolution}`}`
  const where = session === undefined ? item.ledgerSession : `${session.id} ${JSON.stringify(session.name)}`

  // An open decision's options are drawn as rows to press, not as text.
  const isPressable = item.status === 'open' && item.options.length > 0

  return [
    isPressable ? '' : item.options.length > 0 ? `Options: ${item.options.join('; ')}` : 'No options were offered',
    settled,
    `Raised in ${where} by Claude Code session ${item.sessionId}, ${dayLabel(item.createdAt)}`,
    item.editedAt === null ? '' : `Edited by Claude, ${dayLabel(item.editedAt)}`,
    item.promotedTo === null ? '' : `Promoted to ${item.promotedTo}`,
  ]
    .filter(Boolean)
    .join('\n')
}

/**
 * Where a decision sits in the ledger, as an answer names it: its project's
 * folder, its topic or `Unsorted`, and its ledger session with that
 * session's name, `wovenspec › code-spec-changes › S-6VMD "Nov 21"`. The
 * project comes first so Claude can name it to `record_decision` when it
 * is not its own.
 */
export const answerPlace = (item: DecisionItem, sessions: readonly LedgerSession[], topics: readonly Topic[]): string => {
  const session = sessions.find(one => one.project === item.project && one.id === item.ledgerSession)
  const topic = session?.topic == null ? undefined : topics.find(one => one.project === item.project && one.id === session.topic)
  const where = session === undefined ? item.ledgerSession : `${session.id} ${JSON.stringify(session.name)}`

  return [projectName(item.project), topic?.name ?? 'Unsorted', where].join(' › ')
}

/**
 * The prompt that answers `item` from the pane: the decision by its ID and
 * `place` ({@link answerPlace}), its question whole, and `option`, the
 * option the person pressed. With `option` null the `Answer:` line is left
 * empty, for a reply the person writes in the prompt box. The text carries
 * the question and answer whole, so Claude needs no lookup to act on it.
 *
 * ```
 * From the ledger pane: answering D-A9Z6 in wovenspec › code-spec-changes › S-6VMD "Nov 21", still open.
 * Question: how a suffix match's resolved path reaches the caller
 * Answer: (b) Reword 3.12: the caller derives the path
 * ```
 */
export const answerText = (item: DecisionItem, place: string, option: string | null): string =>
  [`${ANSWER_LEAD} ${item.id} in ${place}, still open.`, `Question: ${item.title}`, `Answer: ${option ?? ''}`].join('\n')

/**
 * The reply a prompt the person sent makes to an open decision, when it
 * opens as {@link answerText} does: one drafted from `Something else…`,
 * sent. The reply's text is what follows `Answer: `, to the prompt's end,
 * trimmed; the person may have written past that line, or changed the
 * question's, so no more of the draft is assumed. The ID is matched with
 * the project's folder name from the place. Null when the prompt opens
 * otherwise, or no single open decision matches.
 */
export const draftedReply = (prompt: string, items: readonly Item[]): { key: ItemKey; text: string } | null => {
  const opening = new RegExp(`^${ANSWER_LEAD} (\\S+) in (.+?) › `).exec(prompt)
  if (opening === null) return null
  const [, id, project] = opening
  const matches = items.filter(
    item => item.kind === 'decision' && item.status === 'open' && item.id === id && projectName(item.project) === project,
  )
  const [only, ...others] = matches
  if (only === undefined || others.length > 0) return null
  const answer = /\nAnswer: ?/.exec(prompt)

  return {
    key: { project: only.project, id: only.id },
    text: answer === null ? '' : prompt.slice(answer.index + answer[0].length).trim(),
  }
}

/**
 * The line an open decision's detail shows while an answer sent from the
 * pane awaits Claude, `Answered (b), Dec 5 · awaiting Claude`; null when
 * none was sent or the decision is settled. An option is named by the
 * label it opens with in parentheses, else by its place in the list; a
 * reply reads `Answered with a reply`, its text shown beneath the line
 * ({@link replyText}).
 */
export const answerLine = (item: DecisionItem): string | null => {
  if (item.status !== 'open' || item.answer === null) return null
  const answer = item.answer
  if (answer.kind === 'reply') return `Answered with a reply, ${dayLabel(answer.at)} · awaiting Claude`
  const label = /^(\([^()\s]+\))\s/.exec(answer.option)?.[1]
  const place = item.options.indexOf(answer.option)
  const name = label ?? (place === -1 ? 'an option' : `option ${place + 1}`)

  return `Answered ${name}, ${dayLabel(answer.at)} · awaiting Claude`
}

/**
 * The text of the reply an open decision awaits Claude with, shown whole
 * beneath {@link answerLine}, so the person sees what they said; null when
 * the latest answer is an option, there is none, or the decision is
 * settled.
 */
export const replyText = (item: DecisionItem): string | null =>
  item.status === 'open' && item.answer?.kind === 'reply' && item.answer.text !== '' ? item.answer.text : null

/**
 * Detail text as pane lines `width` wide: each line's trailing spaces
 * trimmed (`bd show` pads its lines), runs of blank lines kept to one,
 * leading and trailing blank lines dropped, and a line too long broken at
 * its last space that fits, or mid-word when none does.
 */
export const wrapDetail = (text: string, width: number): string[] => {
  const room = Math.max(1, width)
  const lines: string[] = []
  for (const raw of text.split('\n')) {
    let line = raw.trimEnd()
    if (line === '' && (lines.length === 0 || lines.at(-1) === '')) continue
    while (line.length > room) {
      const cut = line.lastIndexOf(' ', room)
      const at = cut > 0 ? cut : room
      lines.push(line.slice(0, at).trimEnd())
      line = line.slice(at).trimStart()
    }
    lines.push(line)
  }
  while (lines.at(-1) === '') lines.pop()

  return lines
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
