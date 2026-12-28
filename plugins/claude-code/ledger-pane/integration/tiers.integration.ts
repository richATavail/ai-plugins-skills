/**
 * The store's statements on topics and ledger sessions, through the real
 * program: linking, filing, merging, clearing and pruning. Run with
 * `node --test integration/tiers.integration.ts`.
 */
import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  archiveTopic,
  attachSession,
  carriedTopic,
  answerQuestion,
  closeQuestion,
  clearItem,
  clearTier,
  continueSession,
  editDecision,
  ensureProject,
  findOrCreateTopic,
  isLinked,
  linkSession,
  load,
  logAnswer,
  markTopicAsked,
  mergeTopic,
  moveItemToNewSession,
  keepFirstPrompt,
  openDecision,
  prune,
  putQuestion,
  renameSession,
  renameTopic,
  reopenDecision,
  settleDecision,
  takeNotes,
  trackTicket,
  untrack,
} from '../hooks/store.ts'
import type { ItemKey } from '../types'
import { LATER, NOW, ROOT, decision, link, ready, ticket } from './harness.ts'

// A Claude Code session finds the ledger session it was linked to (a
// resume keeps its ID), and a new one gets a ledger session of its own.
test('linking is stable per Claude Code session', async () => {
  const run = await ready()
  const first = await link(run, 's1')
  assert.match(first, /^S-[0-9A-HJKMNP-TV-Z]{4}$/)
  assert.equal(await link(run, 's1'), first)
  assert.notEqual(await link(run, 's2'), first)
  assert.equal((await load(run)).sessions.length, 2)
})

// A clear takes the items of several chats at once. Each other agent must
// learn which of its own went and what it had not been told of them, from
// whichever tier was cleared, and the session clearing hears of the clear as
// it always has.
for (const tier of ['session', 'topic', 'project'] as const) {
  test(`clearing a ${tier} leaves word for each other agent whose items go`, async () => {
    const run = await ready()
    const session = await link(run, 'mcp:S-0009')
    const topic = await findOrCreateTopic(run, ROOT, 'Parser', 's1', NOW)
    await attachSession(run, { project: ROOT, session }, topic.id, 's1', NOW)
    const elsewhere = await link(run, 's1')
    const make = async (title: string, sessionId: string, at = NOW, where = session) => ({
      project: ROOT,
      tracker: '',
      id: await openDecision(run, decision(where, { title, sessionId }), 'agent', at),
    })
    const answered = await make('Answered', 'mcp:S-0009')
    const dropped = await make('Dropped', 'mcp:S-0009', LATER)
    const other = await make('Another agent’s', 'mcp:S-0010')
    await make('Claude’s', 's1')
    await logAnswer(run, answered, { kind: 'reply', text: 'neither' }, 'mcp:S-0009', NOW)
    await settleDecision(run, dropped, { status: 'dropped', resolution: null }, 'person', 'mcp:S-0009', NOW)
    // An earlier clear's word, still unread, must outlast this one.
    const early = await make('Early', 'mcp:S-0011', NOW, elsewhere)
    await settleDecision(run, early, { status: 'resolved', resolution: 'x' }, 'agent', 'mcp:S-0011', NOW)
    await clearItem(run, early, 's1', NOW)
    // So must word of a ticket the person untracked, which has no row left.
    await trackTicket(run, { project: ROOT, session }, ticket('PROJ-1', 'Fix login', { tracker: 'jira' }), 'agent', 'mcp:S-0011', NOW)
    await untrack(run, { project: ROOT, tracker: 'jira', id: 'PROJ-1' }, 'Fix login', 'mcp:S-0011', NOW)
    // What an agent settled itself, or was already told, is not news to it.
    const own = await make('Settled by it', 'mcp:S-0010')
    await settleDecision(run, own, { status: 'resolved', resolution: 'JSON' }, 'agent', 'mcp:S-0010', NOW)
    await takeNotes(run, 's1')

    const [target, id, name] =
      tier === 'session'
        ? ([{ tier, project: ROOT, session }, session, 'Oct 22'] as const)
        : tier === 'topic'
          ? ([{ tier, project: ROOT, topic: topic.id }, topic.id, 'Parser'] as const)
          : ([{ tier, project: ROOT }, ROOT, 'project'] as const)
    await clearTier(run, target, name, 's1', LATER)

    const heard = async (raiser: string) =>
      (await takeNotes(run, raiser)).map(note => [note.itemId, note.title, note.action, note.detail?.startsWith('{') ? JSON.parse(note.detail) : note.detail])
    const gone = (key: ItemKey, title: string, untold: unknown) => ({ tracker: '', id: key.id, title, untold })
    assert.deepEqual(await heard('mcp:S-0009'), [
      [
        id,
        name,
        'cleared',
        { tier, items: [gone(answered, 'Answered', { action: 'replied', detail: 'neither' }), gone(dropped, 'Dropped', { action: 'dropped', detail: null })] },
      ],
    ])
    assert.deepEqual(await heard('mcp:S-0010'), [
      [id, name, 'cleared', { tier, items: [gone(other, 'Another agent’s', null), gone(own, 'Settled by it', null)].sort((a, b) => (a.id < b.id ? -1 : 1)) }],
    ])
    assert.deepEqual((await heard('mcp:S-0011')).map(([itemId]) => itemId), [early.id, 'PROJ-1'])
    assert.deepEqual(await heard('s1'), [[id, name, 'cleared', tier]])
  })
}

// Whoever is to act on an answer may be away for longer than events are kept.
// Only one that stands is spared: kept past the edit or the reopening that put
// it aside, it would count again.
test('pruning keeps an open decision’s answer only while it stands', async () => {
  const run = await ready()
  const session = await link(run)
  const make = async (title: string) => ({ project: ROOT, tracker: '', id: await openDecision(run, decision(session, { title }), 'agent', NOW) })
  const answer = (key: ItemKey, option: string) => logAnswer(run, key, { kind: 'option', option }, 's1', NOW)
  const waiting = await make('Waiting')
  await answer(waiting, 'SQLite')
  await answer(waiting, 'JSON')
  const edited = await make('Edited')
  await answer(edited, 'SQLite')
  await editDecision(run, edited, { title: 'Edited since', options: null }, 's1', NOW)
  const reopened = await make('Reopened')
  await answer(reopened, 'SQLite')
  await settleDecision(run, reopened, { status: 'resolved', resolution: 'SQLite' }, 'agent', 's1', NOW)
  await reopenDecision(run, reopened, 's1', NOW)
  const settled = await make('Settled')
  await answer(settled, 'SQLite')
  await settleDecision(run, settled, { status: 'resolved', resolution: 'SQLite' }, 'agent', 's1', LATER)

  await prune(run, LATER, null)
  const answers = (await load(run)).items.map(item => [item.title, item.kind === 'decision' ? item.answer : undefined])
  assert.deepEqual(Object.fromEntries(answers), {
    Waiting: { kind: 'option', option: 'JSON', at: NOW },
    'Edited since': null,
    Reopened: null,
    Settled: null,
  })
  assert.deepEqual(await run("SELECT item_id, detail FROM events WHERE action = 'answered';"), [{ item_id: waiting.id, detail: 'JSON' }])
})

// A conversation that goes on under a new ID begins where it was, asked or
// not, and one the ledger never filed begins nowhere.
test('a session that carries on others begins in the topic of the latest', async () => {
  const run = await ready()
  const topic = (await findOrCreateTopic(run, ROOT, 'Parser', 's1', NOW)).id
  const first = await link(run, 's1', topic)
  await markTopicAsked(run, { project: ROOT, session: first }, NOW)
  assert.equal(await isLinked(run, ROOT, 's1'), true)
  assert.equal(await isLinked(run, ROOT, 's2'), false)
  assert.equal(await isLinked(run, '/work/other', 's1'), false)
  assert.equal(await carriedTopic(run, ROOT, ['s7']), null)
  assert.equal(await carriedTopic(run, '/work/other', ['s1']), null)

  const carried = await carriedTopic(run, ROOT, ['s7', 's1'])
  assert.deepEqual(carried, { topic, topicAskedAt: NOW })
  const second = await linkSession(run, { project: ROOT, claudeSession: 's2', name: 'Oct 23', topic: null, topicAskedAt: null, ...carried }, LATER)
  assert.notEqual(second, first)
  const made = (await load(run)).sessions.find(session => session.id === second)
  assert.equal(made?.topic, topic)
  assert.equal(made?.topicAskedAt, NOW)

  // "No topic for now" was an answer too; an archived topic takes no new work.
  await attachSession(run, { project: ROOT, session: second }, null, 's2', LATER)
  assert.deepEqual(await carriedTopic(run, ROOT, ['s1', 's2']), { topic: null, topicAskedAt: NOW })
  await archiveTopic(run, { project: ROOT, topic }, true, 's1', LATER)
  assert.deepEqual(await carriedTopic(run, ROOT, ['s1']), { topic: null, topicAskedAt: null })
})

// The opening prompt is kept whole, once: a later prompt never replaces
// it, and it never renames the session, whose name stays the date until
// the person gives one.
test('a ledger session keeps its first prompt, whole, and its own name', async () => {
  const run = await ready()
  const session = await link(run)
  const key = { project: ROOT, session }
  const long = `first line\n\n${'a long prompt '.repeat(100)}`
  await keepFirstPrompt(run, key, long, NOW)
  await keepFirstPrompt(run, key, 'second', NOW)
  const [kept] = (await load(run)).sessions
  assert.equal(kept?.firstPrompt, long)
  assert.equal(kept?.name, 'Oct 22')
  await renameSession(run, key, 'Mine', 's1', NOW)
  await markTopicAsked(run, key, LATER)
  const [named] = (await load(run)).sessions
  assert.equal(named?.name, 'Mine')
  assert.equal(named?.nameSource, 'person')
  assert.equal(named?.topicAskedAt, LATER)
})

// A topic named again in another case is the same topic, so the topic
// question and the pane never make near-duplicates; quotes and separators
// in a name round-trip.
test('topics are found by name without regard to case', async () => {
  const run = await ready()
  const name = `it's "the parser"; DROP TABLE topics; --`
  const made = await findOrCreateTopic(run, ROOT, name, 's1', NOW)
  assert.equal(made.isNew, true)
  const again = await findOrCreateTopic(run, ROOT, name.toUpperCase(), 's1', NOW)
  assert.deepEqual(again, { id: made.id, isNew: false })
  assert.equal((await load(run)).topics[0]?.name, name)
  assert.deepEqual(await takeNotes(run, 's1'), [{ tracker: '', itemId: made.id, title: name, action: 'created', detail: null }])
})

// Attaching moves the session and so every item in it, and tells Claude
// which topic; a rename may not take another topic's name.
test('sessions attach to topics, and topic names stay unique', async () => {
  const run = await ready()
  const session = await link(run)
  const id = await openDecision(run, decision(session), 'agent', NOW)
  const parser = await findOrCreateTopic(run, ROOT, 'Parser', 's1', NOW)
  const lexer = await findOrCreateTopic(run, ROOT, 'Lexer', 's1', NOW)
  await takeNotes(run, 's1')
  await attachSession(run, { project: ROOT, session }, parser.id, 's1', LATER)
  const ledger = await load(run)
  assert.equal(ledger.sessions[0]?.topic, parser.id)
  assert.equal(ledger.items.find(item => item.id === id)?.ledgerSession, session)
  assert.equal(ledger.topics.find(topic => topic.id === parser.id)?.updatedAt, LATER)
  assert.deepEqual(await takeNotes(run, 's1'), [{ tracker: '', itemId: session, title: 'Oct 22', action: 'attached', detail: 'Parser' }])
  assert.equal(await renameTopic(run, { project: ROOT, topic: lexer.id }, 'PARSER', 's1', NOW), false)
  assert.equal(await renameTopic(run, { project: ROOT, topic: lexer.id }, 'Tokens', 's1', NOW), true)
  await attachSession(run, { project: ROOT, session }, null, 's1', LATER)
  assert.equal((await load(run)).sessions[0]?.topic, null)
})

// What was said on a question is no event, which goes with time: an answer from
// long ago must not leave its question waiting again.
test('pruning takes closed questions, and leaves what was said on open ones', async () => {
  const run = await ready()
  const asked = (words: string) => putQuestion(run, { project: ROOT, topic: null, words, isUrgent: false }, NOW)
  const [answered, closed] = [await asked('Why?'), await asked('When?')]
  await answerQuestion(run, { project: ROOT, id: answered }, { words: 'So.', isAsking: false }, 's1', NOW)
  await closeQuestion(run, { project: ROOT, id: closed }, NOW)
  await prune(run, LATER, null)
  const { questions } = await load(run)
  assert.deepEqual(questions.map(({ id, waits, said }) => [id, waits, said.length]), [[answered, false, 2]])
  assert.deepEqual(await run('SELECT root FROM projects;'), [{ root: ROOT }])
})

// A merge leaves every session of the source in the target and no source
// behind; archiving changes only the topic.
test('topics merge and archive', async () => {
  const run = await ready()
  const a = await link(run, 's1')
  const b = await link(run, 's2')
  const source = await findOrCreateTopic(run, ROOT, 'Old', 's1', NOW)
  const target = await findOrCreateTopic(run, ROOT, 'New', 's1', NOW)
  await attachSession(run, { project: ROOT, session: a }, source.id, 's1', NOW)
  await attachSession(run, { project: ROOT, session: b }, source.id, 's1', NOW)
  await putQuestion(run, { project: ROOT, topic: source.id, words: 'Why?', isUrgent: false }, NOW)
  await takeNotes(run, 's1')
  await mergeTopic(run, { project: ROOT, topic: source.id }, target.id, 's1', LATER)
  let ledger = await load(run)
  assert.deepEqual(ledger.topics.map(topic => topic.id), [target.id])
  assert.deepEqual(ledger.sessions.map(session => session.topic), [target.id, target.id])
  assert.deepEqual(ledger.questions.map(one => one.topic), [target.id])
  assert.deepEqual(await takeNotes(run, 's1'), [{ tracker: '', itemId: source.id, title: 'Old', action: 'merged', detail: 'New' }])
  await archiveTopic(run, { project: ROOT, topic: target.id }, true, 's1', LATER)
  ledger = await load(run)
  assert.equal(ledger.topics[0]?.archivedAt, LATER)
  assert.equal(ledger.sessions.length, 2)
  await archiveTopic(run, { project: ROOT, topic: target.id }, false, 's1', LATER)
  assert.equal((await load(run)).topics[0]?.archivedAt, null)
})

// Continuing an earlier ledger session moves what this session captured
// into it, relinks this session there, and leaves no empty session behind.
test('a session continues an earlier ledger session', async () => {
  const run = await ready()
  const earlier = await link(run, 'old')
  const mine = await link(run, 's1')
  const id = await openDecision(run, decision(mine), 'agent', NOW)
  await continueSession(run, ROOT, mine, earlier, 's1', LATER)
  const ledger = await load(run)
  assert.deepEqual(ledger.sessions.map(session => session.id), [earlier])
  assert.equal(ledger.items.find(item => item.id === id)?.ledgerSession, earlier)
  assert.equal(await link(run, 's1'), earlier)
  assert.equal(await link(run, 'old'), earlier)
})

// Clearing deletes exactly the tier asked for and what is beneath it,
// drops the changes waiting about it for one note naming the clear, and
// leaves the rest of the project alone.
test('clearing a session, a topic and a project', async () => {
  const run = await ready()
  const kept = await link(run, 's0')
  const a = await link(run, 's1')
  const b = await link(run, 's2')
  const topic = await findOrCreateTopic(run, ROOT, 'Parser', 's0', NOW)
  await attachSession(run, { project: ROOT, session: b }, topic.id, 's0', NOW)
  const keptId = await openDecision(run, decision(kept), 'agent', NOW)
  const doomed = await openDecision(run, decision(a), 'agent', NOW)
  await trackTicket(run, { project: ROOT, session: b }, ticket('ws-b1', 'B'), 'tracker', 's1', NOW)
  await settleDecision(run, { project: ROOT, tracker: '', id: doomed }, { status: 'dropped', resolution: null }, 'person', 's1', NOW)
  const asked = async (of: string | null) => putQuestion(run, { project: ROOT, topic: of, words: 'Why?', isUrgent: false }, NOW)
  const [inTopic, inNone] = [await asked(topic.id), await asked(null)]
  await takeNotes(run, 's0')
  await takeNotes(run, 's2')

  await clearTier(run, { tier: 'session', project: ROOT, session: a }, 'Oct 22', 's1', LATER)
  let ledger = await load(run)
  assert.deepEqual(ledger.items.map(item => item.id).sort(), [keptId, 'ws-b1'].sort())
  assert.equal(ledger.sessions.some(session => session.id === a), false)
  // A question is in no session, and goes with its topic.
  assert.deepEqual(ledger.questions.map(one => one.id).sort(), [inTopic, inNone].sort())
  assert.deepEqual(await takeNotes(run, 's1'), [{ tracker: '', itemId: a, title: 'Oct 22', action: 'cleared', detail: 'session' }])
  assert.notEqual(await link(run, 's1'), a)

  await clearTier(run, { tier: 'topic', project: ROOT, topic: topic.id }, 'Parser', 's1', LATER)
  ledger = await load(run)
  assert.deepEqual(ledger.items.map(item => item.id), [keptId])
  assert.deepEqual(ledger.topics, [])
  assert.deepEqual(ledger.questions.map(one => one.id), [inNone])

  await clearTier(run, { tier: 'project', project: ROOT }, 'project', 's1', LATER)
  ledger = await load(run)
  assert.deepEqual(ledger, { items: [], questions: [], topics: [], sessions: [], batch: { isOn: false, held: 0 } })
  assert.deepEqual(await run('SELECT * FROM question_words;'), [])
  assert.deepEqual(await run('SELECT root FROM projects;'), [])
})

// A tier's clear names what it deletes by ID, and a tracker's ID may read
// the same as another tracker's, or as a ledger session's: only events of
// what the tier holds go.
test('clearing a session leaves the events of tickets that share its IDs', async () => {
  const run = await ready()
  const doomed = await link(run, 's1')
  const kept = { project: ROOT, session: await link(run, 's2') }
  await trackTicket(run, { project: ROOT, session: doomed }, ticket('X-1', 'In Jira', { tracker: 'jira' }), 'agent', 's1', NOW)
  await trackTicket(run, kept, ticket('X-1', 'In Azure', { tracker: 'azure' }), 'agent', 's2', NOW)
  await trackTicket(run, kept, ticket(doomed, 'Named as the session is', { tracker: 'jira' }), 'agent', 's2', NOW)
  await clearTier(run, { tier: 'session', project: ROOT, session: doomed }, 'Oct 22', 's1', LATER)
  assert.deepEqual(await run("SELECT tracker, item_id FROM events WHERE action = 'tracked' ORDER BY seq;"), [
    { tracker: 'azure', item_id: 'X-1' },
    { tracker: 'jira', item_id: doomed },
  ])
  assert.equal((await load(run)).items.length, 2)
})

// Pruning keeps every outstanding item however old, and removes a ledger
// session left empty, except the one this session writes to; topics are
// the person's and are never pruned.
test('prune removes old settled items and empty sessions only', async () => {
  const run = await ready()
  const session = await link(run, 's1')
  const empty = await link(run, 's2')
  const mine = await link(run, 's3')
  await findOrCreateTopic(run, ROOT, 'Kept', 's1', NOW)
  const settled = await openDecision(run, decision(session, { status: 'resolved', resolution: 'x' }), 'agent', NOW)
  const outstanding = await openDecision(run, decision(session), 'agent', NOW)
  await prune(run, LATER, { project: ROOT, session: mine })
  const ledger = await load(run)
  assert.deepEqual(ledger.items.map(item => item.id), [outstanding])
  assert.notEqual(settled, outstanding)
  assert.deepEqual(ledger.sessions.map(one => one.id).sort(), [session, mine].sort())
  assert.equal(ledger.sessions.some(one => one.id === empty), false)
  assert.equal(ledger.topics.length, 1)
})

// A project left with nothing (a desktop spare's folder, linked and never
// used) is pruned once old; one with a session or a topic is kept, and so
// is an empty one newer than the cutoff, which another session may be
// about to link a ledger session to.
test('prune removes old empty projects only', async () => {
  const run = await ready()
  const spare = '/home/pat/.claude/spares/spare-1'
  const fresh = '/work/new'
  const topical = '/work/topical'
  await ensureProject(run, spare, null, NOW)
  await ensureProject(run, fresh, null, LATER)
  await ensureProject(run, topical, null, NOW)
  await findOrCreateTopic(run, topical, 'Kept', 's1', NOW)
  await linkSession(run, { project: spare, claudeSession: 's9', name: 'Oct 22', topic: null, topicAskedAt: null }, NOW)
  const mine = await link(run, 's1')
  await prune(run, LATER, { project: ROOT, session: mine })
  const roots = (await run('SELECT root FROM projects ORDER BY root;')).map(row => String(row.root))
  assert.deepEqual(roots, [ROOT, fresh, topical].sort())
})

// A topic, or Unsorted, is a target too: the item gets a ledger session of
// its own there, named as the pane names it and not asked about a topic.
test('an item moved to a topic gets a new session there', async () => {
  const run = await ready()
  const from = await link(run, 's1')
  const parser = await findOrCreateTopic(run, ROOT, 'Parser', 's0', NOW)
  const id = await openDecision(run, decision(from), 'agent', NOW)

  const made = await moveItemToNewSession(run, { project: ROOT, tracker: '', id }, parser.id, 'Oct 23 · Which store?', 's3', LATER)
  assert.notEqual(made, null)
  const ledger = await load(run)
  const session = ledger.sessions.find(one => one.project === ROOT && one.id === made)
  assert.equal(session?.topic, parser.id)
  assert.equal(session?.name, 'Oct 23 · Which store?')
  assert.equal(session?.nameSource, 'prompt')
  assert.equal(session?.topicAskedAt, LATER)
  assert.equal(ledger.items.find(item => item.id === id)?.ledgerSession, made)
  assert.equal((await takeNotes(run, 's3'))[0]?.detail, `${made} (Oct 23 · Which store?) in topic "Parser"`)

  const unsorted = await moveItemToNewSession(run, { project: ROOT, tracker: '', id }, null, 'Oct 23 · Which store?', 's3', LATER)
  assert.equal((await takeNotes(run, 's3'))[0]?.detail, `${unsorted} (Oct 23 · Which store?) in Unsorted`)
  assert.equal(await moveItemToNewSession(run, { project: ROOT, tracker: '', id: 'D-NONE' }, null, 'x', 's3', LATER), null)
  assert.equal((await load(run)).sessions.some(one => one.name === 'x'), false)
})
