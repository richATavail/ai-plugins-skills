/**
 * The pane's tiers: what each one lists, what it folds away, the counts on
 * its rows, its breadcrumb, and how the pane moves between tiers. Pure, so
 * `tiers.test.ts` covers every tier without a session; `register.tsx`
 * draws the lines these produce.
 *
 * The tiers are all projects → project → topic → ledger session. A project
 * lists its topics and an Unsorted row for the sessions in no topic; a
 * topic (or Unsorted) lists its ledger sessions with their outstanding
 * items beneath each, which is the topic's roll-up; a ledger session lists
 * its items.
 */
import type { ClearTarget, Item, ItemKey, LedgerSession, Question, RowKey, SessionKey, TierPath, Topic } from '../types'
import { countLabel, isHeld, isOutstanding, isSameItem, projectName } from './model.ts'
import type { Ledger } from './store.ts'

/** What the pane is asked to show, beside the tier. */
export type ViewOptions = {
  // The ledger session this Claude Code session writes to: always listed,
  // even before it holds anything, so it has a place to look.
  current: SessionKey | null
  // Settled items, finished sessions, archived topics and projects with
  // nothing outstanding, which are otherwise folded into a count.
  isShowingSettled: boolean
  // Every outstanding item beneath the tier, rather than its tiers; for
  // the project and all-projects tiers.
  isFlat: boolean
}

/**
 * One line of a tier's view, in the order drawn. A `tier` line is a
 * selectable row that drills into the tier it names; an `item` line is a
 * selectable item; a `heading` groups the lines after it; a `fold` stands
 * for what is folded away.
 */
export type ViewLine =
  | { line: 'heading'; text: string }
  | { line: 'tier'; key: RowKey; label: string; counts: string }
  | { line: 'item'; item: Item }
  | { line: 'fold'; text: string }

/**
 * Outstanding counts: open decisions and outstanding tickets, and of the
 * decisions how many have an answer held, and how many none that stands.
 */
export type Counts = { decisions: number; tickets: number; held: number; left: number }

/** Counts the outstanding items among `items`. */
export const countsOf = (items: readonly Item[]): Counts => ({
  decisions: items.filter(item => item.kind === 'decision' && isOutstanding(item)).length,
  tickets: items.filter(item => item.kind === 'ticket' && isOutstanding(item)).length,
  held: items.filter(isHeld).length,
  left: items.filter(item => item.kind === 'decision' && isOutstanding(item) && !isHeld(item) && item.answer === null).length,
})

/** Whether two ledger session keys name the same session. */
const isSame = (key: SessionKey | null, project: string, session: string): boolean =>
  key !== null && key.project === project && key.session === session

/** Every project the ledger knows of, by folder name; the current one is always among them. */
export const projectsOf = (ledger: Ledger, current: SessionKey | null): string[] => {
  const roots = new Set<string>([
    ...ledger.items.map(item => item.project),
    ...ledger.topics.map(topic => topic.project),
    ...ledger.sessions.map(session => session.project),
    ...(current === null ? [] : [current.project]),
  ])

  return [...roots].sort((a, b) => projectName(a).localeCompare(projectName(b)) || a.localeCompare(b))
}

/** The ledger sessions of a topic, or of Unsorted when `topic` is null; newest first. */
export const sessionsIn = (ledger: Ledger, project: string, topic: string | null): LedgerSession[] =>
  ledger.sessions.filter(session => session.project === project && session.topic === topic)

/** A ledger session's items, newest first. */
export const itemsOf = (ledger: Ledger, project: string, session: string): Item[] =>
  ledger.items.filter(item => item.project === project && item.ledgerSession === session)

/** The held answers beneath the row `key`, by the decisions they are to. */
export const heldBeneath = (ledger: Ledger, key: RowKey): ItemKey[] => {
  const items =
    key.row === 'project'
      ? ledger.items.filter(item => item.project === key.project)
      : key.row === 'topic'
        ? itemsInTopic(ledger, key.project, key.topic)
        : key.row === 'session'
          ? itemsOf(ledger, key.project, key.session)
          : []

  return items.filter(isHeld).map(({ project, tracker, id }) => ({ project, tracker, id }))
}

/** Every item beneath a topic, or beneath Unsorted when `topic` is null. */
const itemsInTopic = (ledger: Ledger, project: string, topic: string | null): Item[] => {
  const ids = new Set(sessionsIn(ledger, project, topic).map(session => session.id))
  return ledger.items.filter(item => item.project === project && ids.has(item.ledgerSession))
}

/** Whether a ledger session is finished: it holds items and none is outstanding. */
export const isFinished = (items: readonly Item[]): boolean => items.length > 0 && !items.some(isOutstanding)

/** Items in the order a list draws them: decisions before tickets, each newest first as given. */
const ordered = (items: readonly Item[]): Item[] => [
  ...items.filter(item => item.kind === 'decision'),
  ...items.filter(item => item.kind === 'ticket'),
]

/** `n` of a noun, pluralized with an s. */
const several = (n: number, noun: string): string => `${n} ${noun}${n === 1 ? '' : 's'}`

/**
 * A list of items: the outstanding ones, then the settled ones when asked
 * for, else a fold counting them.
 */
const itemLines = (items: readonly Item[], isShowingSettled: boolean): ViewLine[] => {
  const outstanding = ordered(items.filter(isOutstanding))
  const settled = ordered(items.filter(item => !isOutstanding(item)))
  const lines: ViewLine[] = outstanding.map(item => ({ line: 'item', item }))
  if (isShowingSettled) lines.push(...settled.map((item): ViewLine => ({ line: 'item', item })))
  else if (settled.length > 0) lines.push({ line: 'fold', text: `${several(settled.length, 'done item')}; s shows them` })

  return lines
}

/** A topic's display name, marked when archived. */
const topicLabel = (topic: Topic): string => (topic.archivedAt === null ? topic.name : `${topic.name} (archived)`)

/** A ledger session's row label: its ID and name, marked when it is this session's. */
export const sessionLabel = (session: LedgerSession, current: SessionKey | null): string =>
  `${session.id} ${session.name}${isSame(current, session.project, session.id) ? ' ◂ this session' : ''}`

/**
 * The lines a tier shows. Folding hides projects with nothing
 * outstanding, archived topics, finished ledger sessions and settled
 * items, each into a count, until settled is shown. A ledger session that
 * holds nothing is not listed at all, except the current one.
 */
export const tierView = (ledger: Ledger, path: TierPath, options: ViewOptions): ViewLine[] => {
  switch (path.tier) {
    case 'all':
      return options.isFlat ? flatAll(ledger, options) : allView(ledger, options)
    case 'project':
      return options.isFlat ? flatProject(ledger, path.project) : projectView(ledger, path.project, options)
    case 'topic':
      return topicView(ledger, path.project, path.topic, options)
    case 'session':
      return itemLines(itemsOf(ledger, path.project, path.session), options.isShowingSettled)
  }
}

/** All projects: one row each, those with nothing outstanding folded. */
function allView(ledger: Ledger, options: ViewOptions): ViewLine[] {
  const lines: ViewLine[] = []
  let folded = 0
  for (const project of projectsOf(ledger, options.current)) {
    const counts = countsOf(ledger.items.filter(item => item.project === project))
    const isQuiet = counts.decisions + counts.tickets === 0
    if (isQuiet && !options.isShowingSettled && project !== options.current?.project) {
      folded += 1
      continue
    }
    lines.push({ line: 'tier', key: { row: 'project', project }, label: projectName(project), counts: countLabel(counts) })
  }
  if (folded > 0) lines.push({ line: 'fold', text: `${several(folded, 'project')} with nothing outstanding; s shows them` })

  return lines
}

/** A project: its active topics, then Unsorted; archived topics folded. */
function projectView(ledger: Ledger, project: string, options: ViewOptions): ViewLine[] {
  const topics = ledger.topics.filter(topic => topic.project === project)
  const shown = topics.filter(topic => topic.archivedAt === null || options.isShowingSettled)
  const archived = topics.length - shown.length
  const lines: ViewLine[] = shown.map(topic => ({
    line: 'tier',
    key: { row: 'topic', project, topic: topic.id },
    label: topicLabel(topic),
    counts: countLabel(countsOf(itemsInTopic(ledger, project, topic.id))),
  }))
  lines.push({
    line: 'tier',
    key: { row: 'topic', project, topic: null },
    label: 'Unsorted',
    counts: countLabel(countsOf(itemsInTopic(ledger, project, null))),
  })
  if (archived > 0) lines.push({ line: 'fold', text: `${several(archived, 'archived topic')}; s shows them` })

  return lines
}

/**
 * A topic, or Unsorted: each listed ledger session as a row, with its
 * items beneath it. Finished sessions are folded until settled is shown.
 */
function topicView(ledger: Ledger, project: string, topic: string | null, options: ViewOptions): ViewLine[] {
  const lines: ViewLine[] = []
  let finished = 0
  for (const session of sessionsIn(ledger, project, topic)) {
    const items = itemsOf(ledger, project, session.id)
    const isCurrent = isSame(options.current, project, session.id)
    if (items.length === 0 && !isCurrent) continue
    if (isFinished(items) && !options.isShowingSettled && !isCurrent) {
      finished += 1
      continue
    }
    lines.push({
      line: 'tier',
      key: { row: 'session', project, session: session.id },
      label: sessionLabel(session, options.current),
      counts: countLabel(countsOf(items)),
    })
    lines.push(...itemLines(items, options.isShowingSettled))
  }
  if (finished > 0) lines.push({ line: 'fold', text: `${several(finished, 'finished session')}; s shows them` })
  if (lines.length === 0) lines.push({ line: 'fold', text: 'No sessions with anything recorded.' })

  return lines
}

/** A project flattened: every outstanding item, under a heading per topic and Unsorted last. */
function flatProject(ledger: Ledger, project: string): ViewLine[] {
  const groups: { name: string; topic: string | null }[] = [
    ...ledger.topics.filter(topic => topic.project === project).map(topic => ({ name: topicLabel(topic), topic: topic.id })),
    { name: 'Unsorted', topic: null },
  ]
  const lines: ViewLine[] = []
  for (const group of groups) {
    const outstanding = ordered(itemsInTopic(ledger, project, group.topic).filter(isOutstanding))
    if (outstanding.length === 0) continue
    lines.push({ line: 'heading', text: group.name })
    lines.push(...outstanding.map((item): ViewLine => ({ line: 'item', item })))
  }
  if (lines.length === 0) lines.push({ line: 'fold', text: 'Nothing outstanding.' })

  return lines
}

/** Every project flattened: each project's flat view under its name. */
function flatAll(ledger: Ledger, options: ViewOptions): ViewLine[] {
  const lines: ViewLine[] = []
  for (const project of projectsOf(ledger, options.current)) {
    const inner = flatProject(ledger, project).filter(line => line.line !== 'fold')
    if (inner.length === 0) continue
    lines.push(
      ...inner.map(
        (line): ViewLine => (line.line === 'heading' ? { line: 'heading', text: `${projectName(project)} › ${line.text}` } : line),
      ),
    )
  }
  if (lines.length === 0) lines.push({ line: 'fold', text: 'Nothing outstanding.' })

  return lines
}

/**
 * Where the pane opens: the current ledger session's topic, or its
 * project's Unsorted group; every project when there is no current
 * session.
 */
export const homePath = (ledger: Ledger, current: SessionKey | null): TierPath => {
  if (current === null) return { tier: 'all' }
  const session = ledger.sessions.find(one => isSame(current, one.project, one.id))

  return { tier: 'topic', project: current.project, topic: session?.topic ?? null }
}

/**
 * The tier above `path`: a ledger session's topic (or Unsorted), a
 * topic's project, a project's all-projects tier; null above the top.
 */
export const parentPath = (ledger: Ledger, path: TierPath): TierPath | null => {
  switch (path.tier) {
    case 'all':
      return null
    case 'project':
      return { tier: 'all' }
    case 'topic':
      return { tier: 'project', project: path.project }
    case 'session': {
      const session = ledger.sessions.find(one => isSame({ project: path.project, session: path.session }, one.project, one.id))
      return { tier: 'topic', project: path.project, topic: session?.topic ?? null }
    }
  }
}

/** The tier a tier row drills into; null for an item's or a question's row, which expands rather than drills. */
export const pathOf = (key: RowKey): TierPath | null => {
  switch (key.row) {
    case 'project':
      return { tier: 'project', project: key.project }
    case 'topic':
      return { tier: 'topic', project: key.project, topic: key.topic }
    case 'session':
      return { tier: 'session', project: key.project, session: key.session }
    case 'item':
    case 'question':
      return null
  }
}

/** The questions for the agent beneath a tier, newest first: of a session those of its topic, as none is in a session. */
export const questionsAt = (ledger: Ledger, path: TierPath): Question[] => {
  if (path.tier === 'all') return ledger.questions
  const topic = topicAt(ledger, path)

  return ledger.questions.filter(one => one.project === path.project && (path.tier === 'project' || one.topic === topic))
}

/** The topic the person is at in a tier: the tier's own, or its session's; null for none. */
export const topicAt = (ledger: Ledger, path: TierPath): string | null => {
  if (path.tier === 'topic') return path.topic
  if (path.tier !== 'session') return null

  return ledger.sessions.find(one => one.project === path.project && one.id === path.session)?.topic ?? null
}

/**
 * Whether a path still names something: a cleared, merged or pruned tier
 * does not, and the pane then goes home.
 */
export const isLive = (ledger: Ledger, path: TierPath): boolean => {
  switch (path.tier) {
    case 'all':
      return true
    case 'project':
      return true
    case 'topic':
      return path.topic === null || ledger.topics.some(topic => topic.project === path.project && topic.id === path.topic)
    case 'session':
      return ledger.sessions.some(session => session.project === path.project && session.id === path.session)
  }
}

/**
 * One tier named in the breadcrumb: what it reads as, and the tier a click
 * on it shows.
 */
export type Crumb = {
  // `All`, the project's folder name, the topic's name or `Unsorted`, or
  // the ledger session's ID and name.
  label: string
  path: TierPath
}

/**
 * The breadcrumb naming `path` from the top, one {@link Crumb} per tier:
 * `All › plugins-skills › ledger tiers › S-4F2A Oct 25` read as labels.
 * The last crumb is `path` itself; each before it is a tier above, which
 * the pane draws as a button that goes straight there. A session's topic
 * crumb leads to the session's own topic, or Unsorted when it has none.
 */
export const breadcrumb = (ledger: Ledger, path: TierPath): Crumb[] => {
  const all: Crumb = { label: 'All', path: { tier: 'all' } }
  if (path.tier === 'all') return [all]
  const project: Crumb = { label: projectName(path.project), path: { tier: 'project', project: path.project } }
  const topic = (id: string | null): Crumb => ({
    label:
      id === null
        ? 'Unsorted'
        : (ledger.topics.find(one => one.project === path.project && one.id === id)?.name ?? id),
    path: { tier: 'topic', project: path.project, topic: id },
  })
  switch (path.tier) {
    case 'project':
      return [all, project]
    case 'topic':
      return [all, project, topic(path.topic)]
    case 'session': {
      const session = ledger.sessions.find(one => one.project === path.project && one.id === path.session)
      const label = session === undefined ? path.session : `${session.id} ${session.name}`
      return [all, project, topic(session?.topic ?? null), { label, path }]
    }
  }
}

/** Whether two row keys name the same row. */
export const isSameRow = (a: RowKey | null, b: RowKey | null): boolean => {
  if (a === null || b === null || a.row !== b.row || a.project !== b.project) return false
  switch (a.row) {
    case 'project':
      return true
    case 'topic':
      return b.row === 'topic' && a.topic === b.topic
    case 'session':
      return b.row === 'session' && a.session === b.session
    case 'item':
      return b.row === 'item' && isSameItem(a, b)
    case 'question':
      return b.row === 'question' && a.id === b.id
  }
}

/** The active topics of a project, most recently used first, as the topic question offers them. */
export const recentTopics = (ledger: Ledger, project: string): Topic[] =>
  ledger.topics
    .filter(topic => topic.project === project && topic.archivedAt === null)
    .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt))

/** What clearing a tier would delete, for its confirmation. */
export type ClearSummary = {
  // The tier's name: the project's folder, the topic's name, or the
  // ledger session's ID and name.
  name: string
  sessions: number
  decisions: number
  openDecisions: number
  tickets: number
  openTickets: number
  // The person's questions for the agent, which are in a topic and in no session.
  questions: number
  openQuestions: number
}

/** Counts what clearing `target` deletes: its ledger sessions and their items, and the questions for the agent. */
export const clearSummary = (ledger: Ledger, target: ClearTarget): ClearSummary => {
  const sessions = ledger.sessions.filter(
    session =>
      session.project === target.project &&
      (target.tier === 'project' ||
        (target.tier === 'topic' && session.topic === target.topic) ||
        (target.tier === 'session' && session.id === target.session)),
  )
  const ids = new Set(sessions.map(session => session.id))
  const items = ledger.items.filter(item => item.project === target.project && ids.has(item.ledgerSession))
  const decisions = items.filter(item => item.kind === 'decision')
  const tickets = items.filter(item => item.kind === 'ticket')
  const questions = ledger.questions.filter(
    one => one.project === target.project && (target.tier === 'project' || (target.tier === 'topic' && one.topic === target.topic)),
  )
  const name =
    target.tier === 'project'
      ? projectName(target.project)
      : target.tier === 'topic'
        ? (ledger.topics.find(topic => topic.project === target.project && topic.id === target.topic)?.name ?? target.topic)
        : (sessions[0] === undefined ? target.session : `${sessions[0].id} ${sessions[0].name}`)

  return {
    name,
    sessions: sessions.length,
    decisions: decisions.length,
    openDecisions: decisions.filter(isOutstanding).length,
    tickets: tickets.length,
    openTickets: tickets.filter(isOutstanding).length,
    questions: questions.length,
    openQuestions: questions.filter(one => one.closedAt === null).length,
  }
}

/** The clear confirmation's sentence: `Clear topic "parser": 3 sessions, 5 decisions (2 open), 4 tickets (1 open)?` */
export const clearQuestion = (tier: ClearTarget['tier'], summary: ClearSummary): string =>
  `Clear ${tier} "${summary.name}": ${several(summary.sessions, 'session')}, ` +
  `${several(summary.decisions, 'decision')} (${summary.openDecisions} open), ` +
  `${several(summary.tickets, 'ticket')} (${summary.openTickets} open)` +
  (summary.questions === 0 ? '' : `, ${several(summary.questions, 'question')} of yours for Claude (${summary.openQuestions} open)`) +
  `? Tickets in their trackers are untouched.`

/**
 * Where a held item goes when m is pressed: into an existing ledger
 * session, or into a new one made for it under a topic (null for
 * Unsorted).
 */
export type MoveTarget = { into: 'session'; session: string } | { into: 'new'; topic: string | null }

/**
 * Where m would move the held item, from what is selected and shown: a
 * session row's session; an item row's session, so an item can be dropped
 * among those it belongs with in a topic's view; a topic or Unsorted row,
 * as a new session there; with nothing selected inside a session, that
 * session. Null where m has nowhere to put it: another project, the
 * session it is already in, a project row, or an item that is gone.
 */
export const moveTarget = (ledger: Ledger, held: ItemKey, selected: RowKey | null, path: TierPath): MoveTarget | null => {
  const item = ledger.items.find(one => isSameItem(one, held))
  if (item === undefined) return null
  const into = (session: string): MoveTarget | null => (session === item.ledgerSession ? null : { into: 'session', session })
  if (selected === null) return path.tier === 'session' && path.project === held.project ? into(path.session) : null
  if (selected.project !== held.project) return null
  switch (selected.row) {
    case 'session':
      return into(selected.session)
    case 'item': {
      const beside = ledger.items.find(one => isSameItem(one, selected))
      return beside === undefined ? null : into(beside.ledgerSession)
    }
    case 'topic':
      return { into: 'new', topic: selected.topic }
    case 'project':
    case 'question':
      return null
  }
}
