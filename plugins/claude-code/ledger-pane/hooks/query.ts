/**
 * What the `query_ledger` tool takes and answers: the ledger's tickets,
 * decisions and the person's questions, by status, for a session, a topic or the project, or what it
 * holds of one item. Pure, so `query.test.ts` covers it without a session;
 * `register.tsx` refreshes the beads and reads the ledger before asking it.
 */
import type { DecisionItem, Item, LedgerSession, Question, SessionKey, TicketItem, Topic } from '../types'
import { GONE, clip, dayLabel, isBead, isOutstanding, isRaisedElsewhere, itemName, statusText } from './model.ts'
import { questionLine, questionText } from './questions.ts'
import type { Ledger } from './store.ts'
import { LEAVE_THEM } from './telling.ts'

// `bead` is the tickets of `bd`; `ticket` is every tracker's, those included.
const KINDS = ['ticket', 'bead', 'decision', 'question', 'all'] as const
const STATUSES = ['open', 'closed', 'all'] as const
const SCOPES = ['session', 'topic', 'project'] as const

/** How many closed items a list holds unless told otherwise: enough to see what was lately done. */
const DEFAULT_LIMIT = 50

/** A call of the `query_ledger` tool for a list, checked, its defaults filled in. */
export type ListQuery = {
  kind: (typeof KINDS)[number]
  // `open` is what the pane calls outstanding (`isOutstanding`), whatever
  // the item's own status word; `closed` is everything else.
  status: (typeof STATUSES)[number]
  scope: (typeof SCOPES)[number]
  // A topic's name or ID as Claude gave it, not yet looked up; null for the
  // session's own.
  topic: string | null
  // The most closed items to list; open ones are never left out.
  limit: number
}

/** A call of the `query_ledger` tool for one item, by its ID. */
export type Lookup = { id: string }

/** The `query_ledger` tool's input schema, as the model reads it. */
export const QUERY_SCHEMA = {
  type: 'object',
  properties: {
    kind: { type: 'string', enum: KINDS, description: 'which items to list: tickets of any tracker, beads (the tickets of bd) alone, decisions, or questions the person put down for you; all by default' },
    status: {
      type: 'string',
      enum: STATUSES,
      description:
        'open (the default): open decisions, and tickets not yet closed, such as those in progress or blocked; ' +
        'closed: resolved and dropped decisions, and tickets closed, or gone from bd; all: both',
    },
    scope: {
      type: 'string',
      enum: SCOPES,
      description: 'this session only, its topic (the default), or the whole project',
    },
    topic: {
      type: 'string',
      description: "another topic of this project, by its name or ID (T-XXXX); omit for this session's topic",
    },
    limit: {
      type: 'integer',
      minimum: 1,
      description: `how many closed items to list, the last closed first; ${DEFAULT_LIMIT} by default. Open items are always all listed`,
    },
    id: {
      type: 'string',
      description:
        'a decision ID (D-XXXX) or a ticket ID, alone or after its tracker as a list prints it (jira PROJ-41), and no other input: that decision in full, with its options, answer or outcome, and origin; ' +
        'or that ticket, with its link and origin; or a question of the person’s (Q-XXXX), with all that was said on it',
    },
  },
} as const

/**
 * Checks the tool's input, which the model wrote: a list to make, an
 * item to look up, or the sentence to refuse it with. A value not offered is refused rather than defaulted,
 * since the answer would pass for the one asked for.
 */
export const queryRequest = (input: Readonly<Record<string, unknown>>): ListQuery | Lookup | { refusal: string } => {
  const id = input.id ?? null
  if (id !== null) {
    if (typeof id !== 'string' || id.trim() === '') return { refusal: 'id must be a decision, ticket or question ID.' }
    const beside = ['kind', 'status', 'scope', 'topic', 'limit'].filter(key => (input[key] ?? null) !== null)
    return beside.length > 0 ? { refusal: `id goes alone, without ${beside.join(', ')}.` } : { id: id.trim() }
  }
  const kind = KINDS.find(one => one === (input.kind ?? 'all'))
  if (kind === undefined) return { refusal: `kind must be one of ${KINDS.join(', ')}.` }
  const status = STATUSES.find(one => one === (input.status ?? 'open'))
  if (status === undefined) return { refusal: `status must be one of ${STATUSES.join(', ')}.` }
  const scope = SCOPES.find(one => one === (input.scope ?? 'topic'))
  if (scope === undefined) return { refusal: `scope must be one of ${SCOPES.join(', ')}.` }
  const limit = input.limit ?? DEFAULT_LIMIT
  if (typeof limit !== 'number' || !Number.isInteger(limit) || limit < 1) {
    return { refusal: 'limit must be a whole number, 1 or more.' }
  }
  const given = input.topic ?? null
  if (given === null) return { kind, status, scope, topic: null, limit }
  if (typeof given !== 'string' || given.trim() === '') return { refusal: 'topic must be a topic name or ID.' }
  if (scope !== 'topic') return { refusal: 'topic goes only with scope "topic".' }

  return { kind, status, scope, topic: given.trim(), limit }
}

/** Text on one line: an item is one line of the answer, whatever its text holds. */
const flat = (text: string): string => text.replace(/\s+/g, ' ').trim()

/** The topic `given` names among a project's `topics`: by ID, else by name in any case. */
const topicNamed = (given: string, topics: readonly Topic[]): Topic | undefined =>
  topics.find(topic => topic.id === given) ?? topics.find(topic => topic.name.toLowerCase() === given.toLowerCase())

/** What a query covers: the heading's words for it, and the ledger sessions in it. */
type Coverage = {
  label: string
  sessions: readonly LedgerSession[]
  // Whether a question in this topic, null for none, is covered.
  hasQuestionsOf: (topic: string | null) => boolean
}

/**
 * What the query covers among the project's `topics` and `sessions`, or
 * the refusal of a topic it does not have. A session in no topic covers
 * itself alone, and its label says so.
 */
const coverageOf = (
  query: ListQuery,
  topics: readonly Topic[],
  sessions: readonly LedgerSession[],
  current: SessionKey,
): Coverage | { refusal: string } => {
  if (query.scope === 'project') return { label: 'This project', sessions, hasQuestionsOf: () => true }
  const own = sessions.filter(session => session.id === current.session)
  // A question is in no session, so a session's are those of its topic.
  const ofOwn = (topic: string | null): boolean => topic === (own[0]?.topic ?? null)
  if (query.scope === 'session') return { label: 'This session', sessions: own, hasQuestionsOf: ofOwn }
  const wanted = query.topic ?? own[0]?.topic ?? null
  if (wanted === null) return { label: 'This session (in no topic)', sessions: own, hasQuestionsOf: ofOwn }
  const topic = topicNamed(wanted, topics)
  if (topic === undefined) {
    const active = topics.filter(one => one.archivedAt === null).map(one => one.name)
    const offer = active.length === 0 ? 'It has no active topics.' : `Its topics: ${active.join(', ')}.`
    return { refusal: `No topic ${JSON.stringify(wanted)} in this project. ${offer}` }
  }

  return {
    label: `Topic ${JSON.stringify(topic.name)}`,
    sessions: sessions.filter(session => session.topic === topic.id),
    hasQuestionsOf: of => of === topic.id,
  }
}

/** How much of an answer given in the pane a list line carries; a lookup by ID gives it whole. */
const ANSWER_WIDTH = 80

/** What the person said in the pane of a decision still open; null when they have said nothing. */
const awaitingAnswer = (item: DecisionItem): { text: string; at: string } | null => {
  if (item.status !== 'open' || item.answer === null) return null
  const { answer } = item

  return { text: answer.kind === 'option' ? answer.option : answer.text, at: answer.at }
}

/**
 * What an answer given in the pane waits on: Claude to settle the decision, or
 * the other agent that raised it, whose it is to settle and not Claude's.
 */
const unsettled = (item: DecisionItem): string => (isRaisedElsewhere(item) ? 'awaiting the agent that raised it' : 'not yet settled')

/**
 * The name, kind, status and title every answer names an item by. A bead's
 * kind reads `bead` and its status is `bd`'s word; any other ticket's word
 * need not say whether it is closed, so its status reads `open` or `closed`
 * and the word follows the title, with the day it is from.
 */
const itemHeading = (item: Item, liveTrackers: ReadonlySet<string>): string => {
  if (item.kind === 'decision' || isBead(item)) {
    return `${item.id}  ${item.kind === 'decision' ? 'decision' : 'bead'}  ${item.status}  ${flat(item.title)}`
  }
  const reported = statusText(item, liveTrackers.has(item.tracker))

  return `${itemName(item)}  ticket  ${isOutstanding(item) ? 'open' : 'closed'}  ${flat(item.title)}${reported === '' ? '' : ` (${reported})`}`
}

/** An item's line in a list, naming its ledger session when that is not the current one. */
const itemLine = (item: Item, current: SessionKey, liveTrackers: ReadonlySet<string>): string => {
  const awaiting = item.kind === 'decision' ? awaitingAnswer(item) : null
  const answered =
    item.kind !== 'decision' || awaiting === null
      ? ''
      : ` (answered in the pane: ${clip(flat(awaiting.text), ANSWER_WIDTH)}; ${unsettled(item)})`
  const where = item.ledgerSession === current.session ? '' : ` [${item.ledgerSession}]`

  return `${itemHeading(item, liveTrackers)}${answered}${where}`
}

/** Decisions before tickets, each kind in the order given. */
const byKind = (items: readonly Item[]): Item[] => [
  ...items.filter(item => item.kind === 'decision'),
  ...items.filter(item => item.kind === 'ticket'),
]

/** Newest settled first. Times are ISO 8601 in UTC, which sort as text. */
const bySettled = (a: Item, b: Item): number => {
  const [left, right] = [a.settledAt ?? '', b.settledAt ?? '']
  if (left === right) return 0

  return left < right ? 1 : -1
}

/**
 * The answer to a query for questions alone: the open ones first, then the
 * closed ones up to the limit. `isUnattended` is as in {@link queryAnswer}.
 */
const questionList = (label: string, asked: readonly Question[], query: ListQuery, isUnattended: boolean): string => {
  const open = query.status === 'closed' ? [] : asked.filter(one => one.closedAt === null)
  const closed = query.status === 'open' ? [] : asked.filter(one => one.closedAt !== null)
  const waiting = open.filter(one => one.waits).length
  const counts = [
    ...(query.status === 'closed' ? [] : [`${open.length} open, ${waiting} of them waiting${isUnattended ? '' : ' for you'}`]),
    ...(query.status === 'open' ? [] : [`${closed.length} closed`]),
  ]

  return [
    `${label} (questions only): ${counts.join('; ')}`,
    ...(isUnattended && waiting > 0 ? [LEAVE_THEM] : []),
    ...[...open, ...closed.slice(0, query.limit)].map(questionLine),
  ].join('\n')
}

/**
 * The tool's answer to a list `query`, asked from the ledger session
 * `current`: a heading that says what is covered and counts the statuses
 * asked for, then an item to a line, open before closed and decisions
 * before tickets. Open items are all listed, newest first as `ledger` holds
 * them; closed ones up to the query's limit, the last closed first.
 *
 * It is an index: options, outcomes and origins are left to
 * {@link lookupAnswer}, since a topic can hold hundreds of items and
 * the answer goes into Claude's context. `staleBecause` is why the beads
 * could not be refreshed, null when they were or none was asked for.
 * `liveTrackers` are those whose tickets the ledger can ask about, as
 * `statusText` takes them.
 * `isUnattended` says that nobody uses the chat that asks, so that no question
 * is its own to answer.
 *
 * ```
 * Topic "Parser": 1 open, 1 closed
 * D-7KQ2  decision  open  Which store?
 * ws-k2  bead  closed  Add the schema [S-3PZ8]
 * ```
 */
export const queryAnswer = (
  ledger: Ledger,
  current: SessionKey,
  query: ListQuery,
  staleBecause: string | null,
  liveTrackers: ReadonlySet<string>,
  isUnattended = false,
): { text: string } | { refusal: string } => {
  const isHere = (one: { project: string }): boolean => one.project === current.project
  const sessions = ledger.sessions.filter(isHere)
  const coverage = coverageOf(query, ledger.topics.filter(isHere), sessions, current)
  if ('refusal' in coverage) return coverage

  const covered = new Set(coverage.sessions.map(session => session.id))
  const isAsked = (item: Item): boolean => query.kind === 'all' || (query.kind === 'bead' ? isBead(item) : item.kind === query.kind)
  const items = ledger.items.filter(item => isHere(item) && covered.has(item.ledgerSession) && isAsked(item))
  const open = query.status === 'closed' ? [] : items.filter(isOutstanding)
  const closed = query.status === 'open' ? [] : items.filter(item => !isOutstanding(item)).sort(bySettled)
  // Cut before grouping by kind, or many decisions would crowd out every ticket.
  const shown = closed.slice(0, query.limit)
  const asked = ledger.questions.filter(one => isHere(one) && coverage.hasQuestionsOf(one.topic) && (query.kind === 'question' || query.kind === 'all'))
  if (query.kind === 'question') return { text: questionList(coverage.label, asked, query, isUnattended) }
  // With the rest only what waits for Claude here: the others wait on nobody, or on another chat.
  const waiting = query.status === 'closed' || isUnattended ? [] : asked.filter(one => one.waits)

  const cut = shown.length < closed.length ? ` (the last ${shown.length} closed shown; limit sets how many)` : ''
  const counts = [
    ...(query.status === 'closed' ? [] : [`${open.length} open`]),
    ...(query.status === 'open' ? [] : [`${closed.length} closed${cut}`]),
  ]
  const only = query.kind === 'all' ? '' : ` (${query.kind}s only)`
  const text = [
    `${coverage.label}${only}: ${counts.join(', ')}`,
    ...[...byKind(open), ...byKind(shown)].map(item => itemLine(item, current, liveTrackers)),
    ...(waiting.length === 0 ? [] : ['Questions the person put down for you, to answer with answer_question when it suits the work:', ...waiting.map(questionLine)]),
    ...(staleBecause === null ? [] : [`Warning: bead statuses may be stale: ${flat(staleBecause)}`]),
  ].join('\n')

  return { text }
}

/** The ledger session an item is in, by ID and name, and the day it was recorded. */
const originOf = (item: Item, ledger: Ledger): string => {
  const session = ledger.sessions.find(one => one.project === item.project && one.id === item.ledgerSession)
  const where = session === undefined ? item.ledgerSession : `${session.id} ${JSON.stringify(session.name)}`

  return `${where}, ${dayLabel(item.createdAt)}`
}

/** The sentence that sends Claude to `bd`, which holds all of a bead but its title and status. */
const beadPointer = (id: string): string => `${id} is a bead; run bd show ${id}.`

/** Whether `bd` had the bead no longer when it was last asked, so that the ledger holds all there is of it. */
const isGone = (item: Item): boolean => isBead(item) && item.status === GONE

/**
 * All the ledger holds of a decision. The options are a line each, since
 * one may hold any separator.
 */
const decisionText = (item: DecisionItem, ledger: Ledger, liveTrackers: ReadonlySet<string>): string => {
  const awaiting = awaitingAnswer(item)
  const outcome = item.resolution === null ? '' : `: ${item.resolution}`

  return [
    itemHeading(item, liveTrackers),
    ...(item.options.length === 0 ? [] : ['Options:', ...item.options.map(option => `- ${flat(option)}`)]),
    ...(awaiting === null ? [] : [`Answered in the pane, ${dayLabel(awaiting.at)}, ${unsettled(item)}: ${awaiting.text}`]),
    ...(item.status === 'open' ? [] : [`${item.status === 'resolved' ? 'Resolved' : 'Dropped'}${outcome}`]),
    `Raised in ${originOf(item, ledger)}`,
    ...(item.editedAt === null ? [] : [`Edited, ${dayLabel(item.editedAt)}`]),
    ...(item.promotedTo === null ? [] : [`Promoted to ${item.promotedTo}`]),
  ].join('\n')
}

/** All the ledger holds of a ticket outside `bd`, or of a bead gone from it: its line, its link and where it was recorded. */
const ticketText = (item: TicketItem, ledger: Ledger, liveTrackers: ReadonlySet<string>): string =>
  [
    itemHeading(item, liveTrackers),
    ...(isGone(item) ? [`bd did not have it when last asked. If it was restored since, bd show ${item.id} opens it.`] : []),
    ...(item.url === null ? [] : [`Link: ${item.url}`]),
    `Recorded in ${originOf(item, ledger)}`,
  ].join('\n')

/**
 * The tool's answer to a lookup of `id` in the current project: all the
 * ledger holds of the item it names, by its ID or as a list prints it
 * (`jira PROJ-41`). Several trackers may have the ID, and
 * then each one's answer follows in turn after a blank line, since taking
 * one would hide the rest. A bead is refused with the command that shows
 * it, or, among others, has that sentence in its place; one gone from `bd` is
 * answered from the ledger, as nothing else holds it.
 *
 * ```
 * D-7KQ2  decision  open  Which store?
 * Options:
 * - SQLite
 * - plugin store
 * Answered in the pane, Dec 5, not yet settled: SQLite
 * Raised in S-3PZ8 "Oct 22", Oct 22
 * ```
 *
 * ```
 * jira PROJ-41  ticket  open  Fix login (In Progress, as of Dec 21)
 * Link: https://example.atlassian.net/browse/PROJ-41
 * Recorded in S-3PZ8 "Oct 22", Oct 22
 * ```
 *
 * `whose` says for whom a question waits, where that is not this chat.
 */
export const lookupAnswer = (
  ledger: Ledger,
  current: SessionKey,
  id: string,
  liveTrackers: ReadonlySet<string>,
  whose: string | null = null,
): { text: string } | { refusal: string } => {
  const question = ledger.questions.find(one => one.project === current.project && one.id === id)
  if (question !== undefined) return { text: questionText(question, whose) }
  const named = ledger.items.filter(item => item.project === current.project && (item.id === id || itemName(item) === id))
  if (named.length === 0) return { refusal: `No decision, ticket or question ${id} in this project.` }
  if (named.every(item => isBead(item) && !isGone(item))) return { refusal: beadPointer(id) }
  const texts = named.map(item => {
    if (item.kind === 'decision') return decisionText(item, ledger, liveTrackers)
    return isBead(item) && !isGone(item) ? beadPointer(id) : ticketText(item, ledger, liveTrackers)
  })

  return { text: texts.join('\n\n') }
}
