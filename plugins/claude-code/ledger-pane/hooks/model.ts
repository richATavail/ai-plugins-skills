/**
 * What the pane's rows say and what Claude is told, computed from the
 * items: row labels, ledger session names, the texts composed for the
 * model, and the checking of the tool's input. Pure, so `model.test.ts`
 * covers it without a session. Which rows a tier shows is `tiers.ts`'s.
 */
import type { Batch, DecisionItem, Item, ItemKey, LedgerSession, TicketItem, Topic } from '../types'
import { BEADS } from './beads.ts'
import { CHOOSE_LATER, NO_TOPIC, TOPIC_HEADER, TOPIC_QUESTION } from './capture.ts'
import { OTHER_AGENT } from './store.ts'
import type { Note, Settlement } from './store.ts'

/**
 * Whether an item belongs in the outstanding group: an open decision, or a
 * ticket its tracker does not count as closed. Its settled time says so,
 * since the status words that mean closed differ by tracker.
 */
export const isOutstanding = (item: Item): boolean => item.settledAt === null

/** Whether two keys name the same item; an ID alone does not, as two trackers may each have it. */
export const isSameItem = (a: ItemKey, b: ItemKey): boolean =>
  a.project === b.project && a.tracker === b.tracker && a.id === b.id

/** Whether an item, or a key naming one, is a bead: a ticket the `bd` tracker holds. */
export const isBead = (item: { tracker: string }): boolean => item.tracker === BEADS.name

/**
 * What an item is called: a decision or bead by its ID, any other ticket by
 * its tracker too, `jira PROJ-41`, since two trackers may share an ID.
 */
export const itemName = (item: { tracker: string; id: string }): string =>
  item.tracker === '' || isBead(item) ? item.id : `${item.tracker} ${item.id}`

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
  text.length <= width ? text : `${cutTo(text, Math.max(0, width - 1))}…`

/** The start of a text, at most `length` long, never ending in half a surrogate pair. */
export const cutTo = (text: string, length: number): string => {
  if (text.length <= length) return text
  const isSplit = /[\ud800-\udbff]/.test(text[length - 1] ?? '')

  return text.slice(0, isSplit ? length - 1 : length)
}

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

/** The status of a bead that `bd` had no longer when it was last asked. */
export const GONE = 'gone'

/** Whether an agent other than Claude raised the item, through the ledger's MCP server. */
export const isRaisedElsewhere = (item: Item): boolean => item.sessionId.startsWith(OTHER_AGENT)

/** Whom the person's change to an item is told to: the other agent that raised it, else this Claude Code session. */
export const toldTo = (item: Item, sessionId: string): string => (isRaisedElsewhere(item) ? item.sessionId : sessionId)

/** That a decision someone went to settle is settled already, and how: `D-7KQ2 is already resolved: SQLite.` */
export const settledText = (id: string, { status, resolution }: Settlement): string => {
  const outcome = resolution === null ? status : `${status}: ${resolution}`

  return `${id} is already ${outcome}${/[.!?]$/.test(outcome) ? '' : '.'}`
}

/**
 * A ticket's status as the pane and Claude are shown it: its tracker's
 * word, with the day it was reported, `In Progress, as of Dec 21`; empty
 * when none was. The day is left out for a bead, and where `isLive`, the
 * ledger being able to ask the tracker, and the status is its answer to the
 * last ask: a later ask that failed leaves the two times apart.
 */
export const statusText = (item: TicketItem, isLive: boolean): string => {
  if (item.status === '') return ''
  const isFresh = isBead(item) || (isLive && item.checkedAt === item.reportedAt)

  return isFresh ? item.status : `${item.status}, as of ${dayLabel(item.reportedAt)}`
}

/**
 * One item's label: a mark for its kind and standing, its name, the title,
 * a ticket's status ({@link statusText}) unless it is a bead's plain
 * `open`, and `↩` for an item recorded by another Claude Code session.
 * `liveTrackers` are those whose tickets the ledger can ask about. For
 * example `? D-7KQ2 Which store?` for an open decision, `● ws-a1 Fix the
 * parser [in_progress] ↩` for a bead, `● jira PROJ-41 Fix login [In
 * Progress, as of Dec 21]` for another ticket. Whole: the pane wraps a label
 * wider than itself, so a long title can be read where it is listed.
 */
export const rowLabel = (item: Item, isCarried: boolean, liveTrackers: ReadonlySet<string>): string => {
  const mark = item.kind === 'decision' ? decisionMark(item) : isOutstanding(item) ? '●' : '○'
  const isPlain = item.kind === 'decision' || (isBead(item) && item.status === 'open')
  const status = isPlain ? '' : statusText(item, liveTrackers.has(item.tracker))
  const carried = isCarried ? ' ↩' : ''
  const held = item.kind === 'decision' ? heldLabel(item) : ''

  return `${mark} ${itemName(item)} ${item.title}${status === '' ? '' : ` [${status}]`}${carried}${held}`
}

/** What a decision's row ends with while an answer to it is held: the answer, or that it will not be sent. */
const heldLabel = ({ held }: DecisionItem): string => {
  if (held === null) return ''
  const words = clip((held.kind === 'option' ? held.option : held.text).replace(/\s+/g, ' ').trim(), HELD_WIDTH)

  return held.stands ? ` → ${words}` : ` [not sent: ${words}]`
}

/** How much of a held answer a row shows; its detail has it whole. */
const HELD_WIDTH = 40

/** Whether an answer to a decision is held that would be sent. */
export const isHeld = (item: Item): boolean => item.kind === 'decision' && item.held?.stands === true

/** `?` waiting on the person, `✎` with their answer held, `✓` resolved, `✗` dropped. */
const decisionMark = (item: DecisionItem): string =>
  isHeld(item) ? '✎' : item.status === 'open' ? '?' : item.status === 'resolved' ? '✓' : '✗'

/** Whether an item was first recorded in another Claude Code session than this one. */
export const isCarriedOver = (item: Item, sessionId: string): boolean => item.sessionId !== sessionId

/**
 * The outstanding counts a tier row carries: `2 ? · 3 ●` for two open
 * decisions and three outstanding tickets; empty when nothing is
 * outstanding. Before them, while answers are held there, how many are and
 * how many decisions are left without one: `3 held, 2 left`.
 */
export const countLabel = (counts: { decisions: number; tickets: number; held: number; left: number }): string =>
  [counts.held > 0 ? `${counts.held} held, ${counts.left} left` : '', counts.decisions > 0 ? `${counts.decisions} ?` : '', counts.tickets > 0 ? `${counts.tickets} ●` : '']
    .filter(Boolean)
    .join(' · ')

/** What the list of the person's changes opens with, wherever Claude is told them. */
const CHANGES_LEAD = 'Since your last turn, the person changed the decision ledger:'

/**
 * What tells Claude the changes the person made in the pane, so it does not
 * act on a list that has moved on; null when there is nothing to tell. It is
 * attached to their next prompt as context, or, with `isInPrompt`, ends an
 * answer the pane sends.
 *
 * Claude reads that answer as the person's own words, and a title may be
 * anyone's: a ticket's is written by whoever filed it, and a session may be
 * named after one. So there an item, topic or session goes by its ID alone.
 */
export const noteText = (notes: readonly Note[], isInPrompt = false): string | null => {
  if (notes.length === 0) return null
  const lines = notes.map(note => {
    const name = itemName({ tracker: note.tracker, id: note.itemId })
    const what = isInPrompt ? name : `${name} (${note.title})`
    switch (note.action) {
      case 'resolved':
        // A ticket is not answered, as a decision is: the person marked it done.
        if (note.tracker !== '') return `marked ${what} as done`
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
        // The detail is the session's ID, then its name in parentheses.
        return `moved ${what} to ledger session ${(isInPrompt ? note.detail?.split(' ')[0] : note.detail) ?? ''}`.trimEnd()
      default:
        return `${note.action} ${what}`
    }
  })

  return [CHANGES_LEAD, ...lines.map(line => `- ${isInPrompt ? line.replace(/\s+/g, ' ') : line}`)].join('\n')
}

/** The system prompt's section, telling Claude when to record decisions and tickets. */
export const PROMPT_SECTION = [
  'Decision ledger: the person tracks open decisions in a pane.',
  'When you ask the person to choose between options in prose, call mcp__ledger-pane__record_decision',
  'with action "open" (a short title and the options) before asking, and with "resolve" (or "drop")',
  'once they answer. When the question or its options change before it is settled, call it with action',
  '"edit" (the id, and a new "title", new "options", or both) instead of dropping it and opening another;',
  'the new options replace the old list whole, and the decision keeps its id.',
  'Questions asked through AskUserQuestion are recorded on their own; do not record',
  'them again. When you create or close a ticket in a tracker other than bd, record it with',
  'mcp__ledger-pane__record_ticket. When the person asks you to add a ticket to the ledger or to this topic,',
  'record it with that tool as well: one that already exists, a bead too. What you record goes in this session,',
  'and so in its topic, or in none while the person has put the session in none. To see what the ledger holds, for example after compaction, call',
  'mcp__ledger-pane__query_ledger: it lists tickets, beads among them, and decisions, open ones in this session\'s topic by default,',
  'or closed ones, another topic, this session or the whole project, and gives one item in full by its id.',
  'Settle a decision as soon as it is',
  `settled. A prompt "${ANSWER_LEAD} D-XXXX in <project> › …" is the person answering`,
  `that decision, and "${ANSWER_LEAD} 3 decisions" the person answering each of those numbered in it:`,
  'a decision stays open until you judge whether its answer settles it and resolve it if so;',
  'when its project is not this session\'s, pass the project as "project" to resolve or drop.',
  'The person also puts questions down there for you, as Q-XXXX, to be taken up when it suits the work: answer one with',
  'mcp__ledger-pane__answer_question and not in the chat alone, for they read it there; an answer is no approval of anything.',
  'You never attach, move or clear ledger sessions or topics, nor move an item already in the ledger; the person does that.',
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
    action: { type: 'string', enum: ['open', 'edit', 'resolve', 'drop'] },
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
  },
  required: ['action'],
} as const

/** One call of the `record_decision` tool, checked. */
export type ToolRequest =
  | { action: 'open'; title: string; options: string[] }
  // null leaves that part as it is; options, when given, replace the list whole.
  | { action: 'edit'; id: string; title: string | null; options: string[] | null; project: string | null }
  | { action: 'resolve'; id: string; resolution: string; project: string | null }
  | { action: 'drop'; id: string; reason: string | null; project: string | null }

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
    default:
      return { refusal: 'action must be one of open, edit, resolve, drop. To list items, call query_ledger.' }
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
 * A decision's detail, as expanded beneath its row: the options offered,
 * how it was settled, where and when it was raised, and when it was last
 * edited, if it was.
 *
 * ```
 * Options: SQLite; JSON
 * Resolved: SQLite
 * Raised in S-3PZ8 "Oct 22", Oct 22
 * Edited, Oct 23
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
    `Raised in ${where}, ${dayLabel(item.createdAt)}`,
    item.editedAt === null ? '' : `Edited, ${dayLabel(item.editedAt)}`,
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

/** One answer of a prompt that may hold several. */
export type PlacedAnswer = { item: DecisionItem; place: string; said: string }

/** `text` with every line but the first set in beneath a number, so that none can pass for the next numbered one. */
const beneath = (text: string): string => text.replace(/\r\n|[\r\n]/g, '\n   ')

/**
 * The prompt that gives Claude every answer that waits: for one, its
 * {@link answerText}; for several, each under a number, all of whose lines are
 * indented, whatever a person or a title may hold.
 */
export const answersText = (answers: readonly PlacedAnswer[]): string => {
  const [only, ...others] = answers
  if (only !== undefined && others.length === 0) return answerText(only.item, only.place, only.said)
  const numbered = answers.map(({ item, place, said }, at) =>
    [`${at + 1}. ${item.id} in ${place}`, `   Question: ${beneath(item.title)}`, `   Answer: ${beneath(said)}`].join('\n'),
  )

  return [`${ANSWER_LEAD} ${answers.length} decisions, all still open. Settle each one, or say what keeps it open.`, '', ...numbered].join('\n')
}

/** What reminds Claude of the decisions `left` open that it was given answers to, and said nothing of. `project` is the session's own. */
export const reminderText = (left: readonly DecisionItem[], project: string | null): string => {
  const names = left.map(item => (item.project === project ? item.id : `${item.id} in ${projectName(item.project)}`))

  return (
    `The person answered these decisions, and they are still open: ${names.join(', ')}. ` +
    'Settle each with mcp__ledger-pane__record_decision if the answer settles it, or tell the person what keeps it open.'
  )
}

/**
 * The reply a prompt the person sent makes to an open decision, when it
 * opens as {@link answerText} does: one drafted from `Something else…`,
 * sent. The reply's text is what follows `Answer: `, to the prompt's end,
 * trimmed; the person may have written past that line, or changed the
 * question's, so no more of the draft is assumed. The changes an answer from
 * the pane ends with ({@link noteText}) are no part of it, when the person
 * goes back to one and sends it again. The ID is matched with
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
  const [said = ''] = prompt.split(`\n\n${CHANGES_LEAD}\n`)
  const answer = /\nAnswer: ?/.exec(said)

  return {
    key: { project: only.project, tracker: only.tracker, id: only.id },
    text: answer === null ? '' : said.slice(answer.index + answer[0].length).trim(),
  }
}

/** Whom an answer to a decision waits for, as the pane says it. */
const awaited = (item: DecisionItem): string => (isRaisedElsewhere(item) ? 'the agent that raised it' : 'Claude')

/**
 * The line an open decision's detail shows while an answer sent from the
 * pane awaits Claude, or the other agent that raised it, `Answered (b), Dec 5 · awaiting Claude`; null when
 * none was sent or the decision is settled. An option is named by the
 * label it opens with in parentheses, else by its place in the list; a
 * reply reads `Answered with a reply`, its text shown beneath the line
 * ({@link replyText}).
 */
export const answerLine = (item: DecisionItem): string | null => {
  if (item.status !== 'open' || item.answer === null) return null
  const answer = item.answer
  if (answer.kind === 'reply') return `Answered with a reply, ${dayLabel(answer.at)} · awaiting ${awaited(item)}`

  return `Answered ${optionName(item, answer.option)}, ${dayLabel(answer.at)} · awaiting ${awaited(item)}`
}

/** How an option is named in a line: by the label it opens with in parentheses, else by its place in the list. */
const optionName = (item: DecisionItem, option: string): string => {
  const place = item.options.indexOf(option)

  return /^(\([^()\s]+\))\s/.exec(option)?.[1] ?? (place === -1 ? 'an option' : `option ${place + 1}`)
}

/**
 * What the detail of a decision says of the answer held to it, with a reply
 * whole; null when none is. One that is not going to be sent is not named by
 * a place in the options, which may be others by now.
 */
export const heldText = (item: DecisionItem): string | null => {
  const { held } = item
  if (held === null) return null
  const words = held.kind === 'option' ? held.option : held.text
  if (!held.stands) return `Not sent, as the question was changed or answered since. You had answered: ${words}`

  return held.kind === 'option' ? `Answered ${optionName(item, held.option)} · held, not sent yet` : `Answered with a reply · held, not sent yet:\n${words}`
}

/**
 * What to say of the answers held in `before` that would have been sent and
 * whose decisions are open no more in `after`, a sentence for each. It is true
 * too of one that was sent between the two, as while the computer slept.
 */
export const heldGone = (before: readonly Item[], after: readonly Item[]): string[] =>
  before.filter(isHeld).flatMap(item => {
    const now = after.find(one => isSameItem(one, item))
    if (now === undefined) return [`${item.id} is no longer in the ledger, so your answer to it is held no more.`]

    return isOutstanding(now) ? [] : [`${item.id} is ${now.status}, so your answer to it is held no more.`]
  })

/** What a chat that begins says while answers are held; null when none are to be. */
export const batchNote = ({ isOn, held }: Batch): string | null => {
  if (!isOn) return null
  if (held === 0) return 'The ledger holds what you answer, in a batch. Press b in /ledger to end it.'

  return `The ledger holds ${held === 1 ? 'an answer' : `${held} answers`} of yours, in a batch. Press b in /ledger to send ${held === 1 ? 'it' : 'them'}.`
}

/** The line that says that answers are held, at every tier while they are; null when they are not. */
export const batchLine = ({ isOn, held }: Batch): string | null => {
  if (!isOn) return null
  if (held === 0) return 'Batch on: what you answer is held until you press b'

  return held === 1 ? 'Batch on: 1 answer held · b sends it' : `Batch on: ${held} answers held · b sends them`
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

/**
 * The most lines of a detail that are drawn. The host draws nothing of a
 * pane whose tree has more than 20,000 nodes, a few of which go to each
 * line, and then the row that would collapse the detail is gone too.
 */
const DETAIL_LINES = 1_000

/**
 * The most characters of a detail that are drawn: half of the 100,000 the
 * host draws of a pane's text, the rest being left for its rows and the
 * indent of each line.
 */
export const DETAIL_LENGTH = 50_000

/**
 * A long text, such as a detail, as the lines drawn of it: wrapped to
 * `width`, and past {@link DETAIL_LINES} cut, with a last line that says so
 * and counts the lines left out: `… cut here: 19000 more lines`. Their
 * number is not known, and not given, when the text itself lost its end:
 * before it came here, as `isCut` says, or past {@link DETAIL_LENGTH}.
 */
export const detailLines = (text: string, width: number, isCut: boolean): string[] => {
  const lines = wrapDetail(cutTo(text, DETAIL_LENGTH), width)
  const left = Math.max(0, lines.length - DETAIL_LINES)
  const isEndLost = isCut || text.length > DETAIL_LENGTH
  if (!isEndLost && left === 0) return lines

  return [...lines.slice(0, DETAIL_LINES), `… cut here: ${isEndLost ? 'there is more' : `${left} more line${left === 1 ? '' : 's'}`}`]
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
