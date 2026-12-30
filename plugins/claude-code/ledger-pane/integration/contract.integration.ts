/**
 * The ledger's rules as the shared cases give them (`contract/ledger-pane`, at
 * the top of the repository), run through the plugin's own code: what each
 * action writes through `store.ts` and the ledger's own program, and what each tool
 * takes. The ledger's other program runs the same cases, which is what keeps
 * the two alike.
 */
import { assert, readdirSync, readFileSync, test } from 'testing'

import { goalsOf, labels } from '../hooks/links.ts'
import { dayLabel, namedAfter, toolRequest } from '../hooks/model.ts'
import {
  answerQuestion,
  beginBatch,
  changeQuestionWords,
  closeQuestion,
  editDecision,
  giveAnswer,
  giveQuestionBead,
  holdQuestion,
  leaveBatch,
  literal,
  load,
  markUrgent,
  moveItem,
  moveItemToNewSession,
  open,
  openDecision,
  putQuestion,
  reopenDecision,
  releaseQuestion,
  seeQuestion,
  settleDecision,
  takeBack,
  takeNotes,
  tellQuestions,
  trackTicket,
  untrack,
  updateTicket,
  writeOnQuestion,
} from '../hooks/store.ts'
import type { Runner } from '../hooks/store.ts'
import type { Question } from '../types'
import { windowsPath } from '../hooks/paths.ts'
import { isAskingBack } from '../hooks/questions.ts'
import { ticketRequest } from '../hooks/tickets.ts'
import { commandFor, parseTrackers } from '../hooks/trackers.ts'
import { LATER, NOW, ROOT, fresh } from './harness.ts'

/** A JSON object whose fields each step or row reads as it needs. */
type Fields = Record<string, unknown>
type Case = {
  start: { topics?: { id: string; name: string }[]; sessions?: { id: string; raiser: string; topic?: string }[]; items?: Fields[]; events?: Fields[] }
  steps: (Fields & { do: string; by?: string; gives: unknown })[]
  end: { items: Fields[]; events: Fields[]; sessions?: Fields[]; held?: Fields[]; questions?: Fields[]; is_on?: boolean }
}

const CASES = new URL('../../../../contract/ledger-pane/', import.meta.url)
const readCase = <T>(path: string): T => JSON.parse(readFileSync(new URL(path, CASES), 'utf8')) as T
const names = (folder: string): string[] => readdirSync(new URL(folder, CASES)).filter(name => name.endsWith('.json'))

/** Inserts one row of `table`, with a value for each column the case leaves out in `base`. */
const insert = (table: string, base: Fields, row: Fields): string => {
  const { is_settled: isSettled, delivered, ...given } = row
  const all: Fields = { ...base, ...given }
  if (table === 'items') all.settled_at = isSettled === true ? NOW : null
  if (table === 'events') all.delivered = delivered === true ? 1 : 0
  if (Array.isArray(all.options)) all.options = JSON.stringify(all.options)
  const v = literal(all)

  return `INSERT INTO ${table} (${Object.keys(all).join(', ')}) VALUES (${Object.keys(all)
    .map(column => `json_extract(${v}, '$.${column}')`)
    .join(', ')});`
}

/** Puts in what a case starts from. */
async function begin(run: Runner, { topics = [], sessions = [], items = [], events = [] }: Case['start']): Promise<void> {
  await run(
    [
      'BEGIN IMMEDIATE;',
      insert('projects', { root: ROOT, first_seen: NOW }, {}),
      ...topics.map(row => insert('topics', { project: ROOT, created_at: NOW, updated_at: NOW }, row)),
      ...sessions.flatMap(({ id, raiser, topic = null }) => [
        insert('sessions', { project: ROOT, id, topic, name: 'Oct 22', name_source: 'date', created_at: NOW, updated_at: NOW }, {}),
        insert('session_links', { claude_session: raiser, project: ROOT, ledger_session: id, linked_at: NOW }, {}),
      ]),
      ...items.map(row =>
        insert(
          'items',
          { project: ROOT, source: 'tool', created_at: NOW, updated_at: NOW, reported_at: row.kind === 'ticket' ? NOW : null },
          row,
        ),
      ),
      ...events.map(row => insert('events', { project: ROOT, at: NOW }, row)),
      'COMMIT;',
    ].join('\n'),
  )
}

/** Does one step as the chat `raiser` does, and returns what it gives. `before` holds the questions as a step read them. */
async function act(
  run: Runner,
  step: Case['steps'][number],
  session: string,
  raiser: string,
  ids: Map<string, string>,
  before: Question[],
): Promise<unknown> {
  const id = ids.get(String(step.id)) ?? String(step.id)
  const text = (field: string): string => String(step[field])
  const decision = { project: ROOT, tracker: '', id }
  const ticket = { project: ROOT, tracker: text('tracker'), id }
  const actor = step.person === true ? 'person' : 'agent'
  const question = { project: ROOT, id }
  const changed = (isChanged: boolean) => ({ kind: isChanged ? 'changed' : 'same' })
  switch (step.do) {
    case 'ask': {
      const asked = { project: ROOT, topic: step.topic as string | null, words: text('words'), isUrgent: step.is_urgent === true }
      ids.set(text('as'), await putQuestion(run, asked, LATER))
      return { kind: 'asked' }
    }
    case 'write':
      return { kind: (await writeOnQuestion(run, question, text('words'), LATER)) ? 'written' : 'missing' }
    case 'hold':
      return changed(await holdQuestion(run, question, text('before')))
    case 'release':
      return changed(await releaseQuestion(run, question))
    case 'change':
      return changed(await changeQuestionWords(run, question, text('before'), text('words'), LATER))
    case 'respond':
      return answerQuestion(run, question, { words: text('words'), isAsking: step.is_asking === true }, raiser, LATER)
    case 'read_questions':
      before.push(...(await load(run)).questions)
      return { kind: 'read' }
    case 'tell': {
      const wanted = (step.ids as string[]).map(one => ids.get(one))
      const read = step.is_read_before === true ? before : (await load(run)).questions
      return { kind: 'told', count: (await tellQuestions(run, ROOT, read.filter(one => wanted.includes(one.id)), raiser)).length }
    }
    case 'close':
      return changed(await closeQuestion(run, question, LATER))
    case 'urgent':
      return changed(await markUrgent(run, question, step.is_urgent === true))
    case 'bead':
      return changed(await giveQuestionBead(run, question, text('bead')))
    case 'see':
      // As many words as there are, where a case gives none.
      return changed(await seeQuestion(run, question, Number(step.read ?? (await load(run)).questions.find(one => one.id === question.id)?.said.length ?? 0)))
    case 'open': {
      const made = await openDecision(
        run,
        {
          project: ROOT,
          ledgerSession: session,
          title: text('title'),
          options: step.options as string[],
          source: 'tool',
          sessionId: raiser,
          status: 'open',
          resolution: null,
        },
        'agent',
        LATER,
      )
      ids.set(text('as'), made)
      return { kind: 'opened' }
    }
    case 'edit':
      return { kind: await editDecision(run, decision, { title: step.title as string | null, options: step.options as string[] | null }, raiser, LATER) }
    case 'settle':
      return settleDecision(run, decision, { status: step.status as 'resolved' | 'dropped', resolution: step.resolution as string | null }, actor, raiser, LATER)
    case 'track': {
      const added = {
        tracker: text('tracker'),
        id,
        title: text('title'),
        status: text('status'),
        isOpen: step.is_open === true,
        isChecked: false,
        url: step.url as string | null,
        source: 'tool',
      } as const
      return { kind: (await trackTicket(run, { project: ROOT, session }, added, 'agent', raiser, LATER)) ? 'tracked' : 'already' }
    }
    case 'update': {
      const change = {
        ...('title' in step ? { title: text('title') } : {}),
        ...('url' in step ? { url: text('url') } : {}),
        ...('status' in step ? { status: text('status') } : {}),
        ...('is_open' in step ? { isOpen: step.is_open === true } : {}),
      }
      return { kind: (await updateTicket(run, ticket, change, 'agent', raiser, LATER)) ? 'updated' : 'missing' }
    }
    case 'answer': {
      const item = (await load(run)).items.find(one => one.id === id)
      const answer = step.kind === 'option' ? ({ kind: 'option', option: text('text') } as const) : ({ kind: 'reply', text: text('text') } as const)
      const editedAt = step.is_read === true && item?.kind === 'decision' ? item.editedAt : null
      return { kind: await giveAnswer(run, decision, answer, { receiver: raiser, isFromPane: false, now: LATER }, { editedAt }) }
    }
    case 'batch':
      await beginBatch(run)
      return { kind: 'on' }
    case 'leave':
      return { kind: 'sent', count: await leaveBatch(run, LATER) }
    case 'take_back':
      return { kind: 'taken', count: await takeBack(run, (step.ids as string[]).map(one => ({ project: ROOT, tracker: '', id: one }))) }
    case 'reopen':
      return { kind: (await reopenDecision(run, decision, raiser, LATER)) ? 'reopened' : 'missing' }
    case 'mark':
      return { kind: (await updateTicket(run, ticket, { isOpen: step.is_open === true }, actor, raiser, LATER)) ? 'updated' : 'missing' }
    case 'untrack': {
      const item = (await load(run)).items.find(one => one.id === id && one.tracker === ticket.tracker)
      return { kind: (await untrack(run, ticket, item?.title ?? '', raiser, LATER)) ? 'untracked' : 'missing' }
    }
    case 'move': {
      const to = step.to as { session: string } | { topic: string | null; name: string }
      if ('session' in to) return { kind: (await moveItem(run, ticket, { project: ROOT, session: to.session }, raiser, LATER)) ? 'moved' : 'missing' }
      const made = await moveItemToNewSession(run, ticket, to.topic, to.name, raiser, LATER)
      if (made !== null) ids.set(text('as'), made)
      return { kind: made === null ? 'missing' : 'moved' }
    }
    case 'answers':
      return (await load(run)).items.flatMap(item => {
        if (item.kind !== 'decision' || item.sessionId !== raiser || item.answer === null) return []
        const { answer } = item
        return [{ id: item.id, kind: answer.kind, text: answer.kind === 'option' ? answer.option : answer.text }]
      })
    case 'take':
      return (await takeNotes(run, raiser)).map(note => ({ id: note.itemId, action: note.action, detail: note.detail }))
    default:
      throw new Error(`no step does ${step.do}`)
  }
}

/** The rows of a query, each cut to the fields the case gives of the row in its place. */
const matching = (found: Fields[], expected: Fields[]): Fields[] =>
  found.map((row, at) => Object.fromEntries(Object.keys(expected[at] ?? row).map(field => [field, row[field]])))

for (const name of names('written/')) {
  // The `why` of each case says what it holds the ledger to.
  test(`written: ${name.replace('.json', '')}`, async () => {
    const { start, steps, end } = readCase<Case>(`written/${name}`)
    const run = fresh()
    await open(run)
    await begin(run, start)
    const raisers = new Map((start.sessions ?? []).map(({ id, raiser }) => [id, raiser]))
    const ids = new Map<string, string>()
    const before: Question[] = []
    for (const [at, step] of steps.entries()) {
      const session = step.by ?? 'S-0001'
      const raiser = raisers.get(session)
      assert.ok(raiser !== undefined, `step ${at + 1} is by ${session}, which the case does not start with`)
      assert.deepEqual(await act(run, step, session, raiser, ids, before), step.gives, `step ${at + 1}, ${step.do}`)
    }
    // A step's name for an ID may stand in any text the case gives.
    const known = (value: unknown): unknown =>
      typeof value === 'string' ? value.replace(/^\$\w+/, name => ids.get(name) ?? name) : value
    const named = (row: Fields): Fields => Object.fromEntries(Object.entries(row).map(([field, value]) => [field, known(value)]))

    // The options are compared as they are stored, since both programs compare
    // that text to tell whether an edit changes them.
    const items = end.items.map(row => ({ ...named(row), ...('options' in row ? { options: JSON.stringify(row.options) } : {}) }))
    const heldItems = (await run('SELECT * FROM items ORDER BY tracker, id;')).map(row => ({
      ...row,
      is_settled: row.settled_at !== null,
      is_reported: row.reported_at !== null,
      is_reported_anew: row.reported_at !== null && row.reported_at !== NOW,
      is_checked: row.checked_at !== null,
      is_updated: row.updated_at !== NOW,
      is_created_anew: row.created_at !== NOW,
    }))
    assert.deepEqual(matching(heldItems, items), items)

    const events = end.events.map(named)
    const heldEvents = (await run('SELECT * FROM events ORDER BY seq;')).map(row => ({ ...row, delivered: row.delivered === 1 }))
    assert.deepEqual(matching(heldEvents, events), events)
    if (end.held !== undefined) {
      const ledger = await load(run)
      const held = (await run('SELECT * FROM held_answers ORDER BY rowid;')).map(row => {
        const item = ledger.items.find(one => one.id === row.item_id)
        return { ...row, stands: item?.kind === 'decision' ? item.held?.stands : undefined }
      })
      assert.equal(held.length, end.held.length)
      assert.deepEqual(matching(held, end.held), end.held)
      assert.deepEqual(ledger.batch, { isOn: end.is_on, held: held.filter(row => row.stands === true).length })
    }
    if (end.questions !== undefined) {
      const made = [...ids.values()]
      const read = (await load(run)).questions.sort((a, b) => made.indexOf(a.id) - made.indexOf(b.id))
      const questions = read.map(one => ({
        id: one.id,
        topic: one.topic,
        is_urgent: one.isUrgent,
        waits: one.waits,
        is_new: one.isNew,
        asks_again: isAskingBack(one),
        is_closed: one.closedAt !== null,
        bead: one.bead,
        told_to: one.toldTo,
        is_told: one.isTold,
        is_held: one.isHeld,
        said: one.said.map(({ who, words, isAsking }) => [who, words, isAsking]),
      }))
      assert.equal(questions.length, end.questions.length)
      const expected = end.questions.map(named)
      assert.deepEqual(matching(questions, expected), expected)
    }
    if (end.sessions === undefined) return
    const sessions = end.sessions.map(named)
    const heldSessions = (await run('SELECT * FROM sessions ORDER BY rowid;')).map(row => ({ ...row, is_asked: row.topic_asked_at !== null }))
    assert.deepEqual(matching(heldSessions, sessions), sessions)
  })
}

test('names: sessions', () => {
  for (const { title, named } of readCase<{ title: string; named: string }[]>('names/sessions.json')) {
    assert.equal(namedAfter(LATER, title), named.replace('DAY', dayLabel(LATER)))
  }
})

test('links: links', () => {
  for (const { text, shown, goals } of readCase<{ text: string; shown: string; goals: string[][] }[]>('links/links.json')) {
    assert.equal(labels(text), shown)
    assert.deepEqual(goalsOf([text]).map(({ goal }) => [goal.kind, goal.target]), goals)
  }
})

/** What each tool's input is read as, in the words of the cases. */
const READERS: Record<string, (input: Fields) => Fields | { refusal: string }> = {
  record_ticket: input => {
    const read = ticketRequest(input)
    if ('refusal' in read) return read
    const { isOpen, ...rest } = read
    return { ...rest, is_open: isOpen }
  },
  record_decision: input => {
    const read = toolRequest(input)
    if ('refusal' in read || read.action === 'open') return read
    // Only the plugin takes a project here; the other program is given a folder.
    const { project, ...rest } = read
    assert.equal(project, null)
    return rest
  },
}

for (const name of names('accepted/')) {
  const tool = name.replace('.json', '')
  // What one program refuses the other must not write, and what both take
  // they must read alike.
  test(`accepted: ${tool}`, () => {
    const read = READERS[tool]
    assert.ok(read !== undefined, `nothing reads ${tool}`)
    for (const { input, reads } of readCase<{ input: Fields; reads?: Fields; refused?: true }[]>(`accepted/${name}`)) {
      const got = read(input)
      if (reads === undefined) assert.ok('refusal' in got, `${JSON.stringify(input)} was read as ${JSON.stringify(got)}`)
      else assert.deepEqual(got, reads, JSON.stringify(input))
    }
  })
}

// A repository or a ticket must not get either program to run what the person
// did not mean.
test('trackers: which settings hold up', () => {
  for (const { settings, kept } of readCase<{ settings: unknown; kept: Fields }[]>('trackers/settings.json')) {
    const { trackers } = parseTrackers(JSON.stringify(settings))
    assert.deepEqual(Object.fromEntries([...trackers].map(([name, { content }]) => [name, content])), kept, JSON.stringify(settings))
  }
})

test('paths: how one of Windows’ is written', () => {
  for (const { given, written } of readCase<{ given: string; written: string }[]>('paths/windows.json')) {
    assert.equal(windowsPath(given), written, given)
  }
})

test('trackers: what a command is filled in with', () => {
  type Filling = { run: string[]; id: string; url: string | null; links: string[]; gives?: string[]; refused?: true }
  for (const one of readCase<Filling[]>('trackers/commands.json')) {
    const filled = commandFor(one.run, one, one.links)
    assert.deepEqual('argv' in filled ? filled.argv : undefined, one.gives, JSON.stringify(one))
  }
})
