/**
 * Answers held in a batch and sent together, and several taken at once,
 * against the ledger's own program: what the shared cases cannot say, since
 * only the plugin sends to Claude Code sessions and gives answers in a pane.
 * Run with `node --test integration/batch.integration.ts`.
 */
import { assert, test } from 'testing'

import {
  askedChats,
  beginBatch,
  clearTier,
  completeFor,
  editDecision,
  ensureProject,
  giveAnswer,
  leaveBatch,
  linkSession,
  load,
  openDecision,
  prune,
  putQuestion,
  readdress,
  returnAnswers,
  sendComplete,
  takeBack,
  takeAnswers,
} from '../hooks/store.ts'
import type { Runner } from '../hooks/store.ts'
import type { ItemKey } from '../types'
import { LATER, NOW, ROOT, decision, itemsOf, link, ready } from './harness.ts'

/** An open decision of the chat `raiser`, by its key. */
const asked = async (run: Runner, raiser = 's1', title = 'Which store?') => {
  const session = await link(run, raiser)
  return { project: ROOT, tracker: '', id: await openDecision(run, decision(session, { sessionId: raiser, title }), 'agent', NOW) }
}

/** The person answers `key` with a reply, in the view unless it is said to be the pane. */
const reply = (run: Runner, key: ItemKey, text: string, receiver = 's1', isFromPane = false) =>
  giveAnswer(run, key, { kind: 'reply', text }, { receiver, isFromPane, now: LATER }, { editedAt: null })

/** A ledger session of its own, where the person may have moved some of a chat's decisions. */
const linkApart = async (run: Runner) => ({ id: await link(run, 'another') })

/** What each of the chats `chats` is given, as the answers' words. */
const wordsFor = async (run: Runner, ...chats: string[]) =>
  (await takeAnswers(run, chats)).map(({ said }) => (said.kind === 'reply' ? said.text : said.option))

// Claude may be about to ask more, so the answers to it wait for the plugin to
// say that it is in no turn, and then all go together.
test('a chat’s set is sent once none of it is unanswered', async () => {
  const run = await ready()
  const [first, second, others] = [await asked(run), await asked(run), await asked(run, 's2')]
  await beginBatch(run)
  assert.equal(await reply(run, first, 'one'), 'held')
  assert.deepEqual([await completeFor(run), await sendComplete(run, ['s1'], LATER)], [[], 0])
  assert.equal(await reply(run, second, 'two'), 'held')
  assert.equal(await reply(run, others, 'three', 's2'), 'held')
  assert.deepEqual(await wordsFor(run, 's1', 's2'), [])
  assert.deepEqual(await completeFor(run), ['s1', 's2'])
  assert.equal(await sendComplete(run, ['s1'], LATER), 2)
  assert.deepEqual([await wordsFor(run, 's1', 's2'), await completeFor(run)], [['one', 'two'], ['s2']])
  assert.deepEqual((await load(run)).batch, { isOn: true, held: 1 })
})

// The person may answer another chat's questions in a pane, whose own chat is
// then told. The set is still that of the chat which raised them.
test('a set answered in two places goes whole, each answer to its own', async () => {
  const run = await ready()
  const [first, second] = [await asked(run), await asked(run)]
  await asked(run, 's2')
  await beginBatch(run)
  await reply(run, first, 'in the pane', 's2', true)
  assert.deepEqual(await completeFor(run), [])
  await reply(run, second, 'in the view')
  assert.deepEqual(await completeFor(run), ['s1', 's2'])
  assert.equal(await sendComplete(run, ['s2'], LATER), 2)
  assert.deepEqual([await wordsFor(run, 's1'), await wordsFor(run, 's2')], [['in the view'], ['in the pane']])
})

// A Claude chat keeps its ID when it works in another project; another
// agent's is only made to be unique in one.
test('a set goes over projects for Claude alone', async () => {
  const run = await ready()
  await ensureProject(run, '/work/other', null, NOW)
  const elsewhere = async (raiser: string) => {
    const session = await linkSession(run, { project: '/work/other', claudeSession: raiser, name: 'Oct 22', topic: null, topicAskedAt: null }, NOW)
    await openDecision(run, { ...decision(session, { sessionId: raiser }), project: '/work/other' }, 'agent', NOW)
  }
  await elsewhere('s1')
  await elsewhere('mcp:S-0001')
  const [ours, theirs] = [await asked(run), await asked(run, 'mcp:S-0001')]
  await beginBatch(run)
  await reply(run, ours, 'one')
  assert.deepEqual(await completeFor(run), [])
  assert.equal(await reply(run, theirs, 'two', 'mcp:S-0001'), 'saved')
})

// After a /clear the pane is beside another chat, which is the one that is
// there to act on what the person says in it. The view's go where they went.
test('answers given in a pane follow it to its next chat', async () => {
  const run = await ready()
  const keys = [await asked(run), await asked(run), await asked(run), await asked(run), await asked(run)]
  const [pane, view, sentInPane, sentInView, letGo] = keys as [ItemKey, ItemKey, ItemKey, ItemKey, ItemKey]
  await reply(run, sentInPane, 'sent in the pane', 's1', true)
  await reply(run, sentInView, 'sent in the view')
  await beginBatch(run)
  // Held in the pane and sent since, it is the pane's still.
  await reply(run, letGo, 'let go', 's1', true)
  await leaveBatch(run, LATER)
  await beginBatch(run)
  await reply(run, pane, 'pane', 's1', true)
  await reply(run, view, 'view')
  await readdress(run, 's1', 's9')
  assert.equal(await leaveBatch(run, LATER), 2)
  assert.deepEqual(await wordsFor(run, 's9'), ['sent in the pane', 'let go', 'pane'])
  assert.deepEqual(await wordsFor(run, 's1'), ['sent in the view', 'view'])
})

// One is written to a chat only outside of the pane, in foreman's view.
test('a question written to a chat follows it to its next, and one that is closed waits for none', async () => {
  const run = await ready()
  const ids: string[] = []
  for (const words of ['Why?', 'When?', 'Who?']) ids.push(await putQuestion(run, { project: ROOT, topic: null, words, isUrgent: false }, NOW))
  await run(`UPDATE questions SET chat = 's1' WHERE id <> '${ids[2]}';
UPDATE questions SET chat = 's2', closed_at = '${LATER}' WHERE id = '${ids[1]}';`)
  assert.deepEqual(await askedChats(run), ['s1'])
  await readdress(run, 's1', 's9')
  assert.deepEqual(await askedChats(run), ['s9'])
})

// A prompt that is refused, or a session that ends, must lose none of several.
test('answers taken together are returned together', async () => {
  const run = await ready()
  const keys = [await asked(run), await asked(run), await asked(run)]
  for (const [at, key] of keys.entries()) await reply(run, key, `answer ${at}`)
  const taken = await takeAnswers(run, ['s1'])
  assert.deepEqual(taken.map(({ key }) => key), keys)
  assert.deepEqual(await wordsFor(run, 's1'), [])
  await returnAnswers(run, taken.map(({ mark }) => mark))
  assert.deepEqual(await wordsFor(run, 's1'), ['answer 0', 'answer 1', 'answer 2'])
})

// The person thought better of it while it was on its way, and it was refused.
test('an answer returned does not come back beside the one held since', async () => {
  const run = await ready()
  const [key, other] = [await asked(run), await asked(run)]
  await reply(run, key, 'old')
  await reply(run, other, 'another')
  const taken = await takeAnswers(run, ['s1'])
  await beginBatch(run)
  await reply(run, key, 'new')
  await returnAnswers(run, taken.map(({ mark }) => mark))
  assert.deepEqual(await wordsFor(run, 's1'), ['another'])
  await leaveBatch(run, LATER)
  assert.deepEqual(await wordsFor(run, 's1'), ['new'])
})

// A version that knows no batch leaves the held one there. Refused, the newer
// one must not make way for what the person had replaced.
test('an answer returned stays, where the one held is the older', async () => {
  const run = await ready()
  const [key] = [await asked(run), await asked(run)]
  await beginBatch(run)
  await reply(run, key, 'old')
  const words = "'person', 'replied', 'new', 0, '2099-01-01T00:00:00.000Z'"
  await run(`INSERT INTO events (project, tracker, item_id, title, session_id, actor, action, detail, delivered, at)
SELECT project, tracker, id, title, 's1', ${words} FROM items WHERE id = '${key.id}';`)
  const taken = await takeAnswers(run, ['s1'])
  await returnAnswers(run, taken.map(({ mark }) => mark))
  await leaveBatch(run, LATER)
  assert.deepEqual(await wordsFor(run, 's1'), ['new'])
})

// The terminal, an editor and the desktop may each run a process of the chat.
test('of many processes sending and taking a set, one gets it all', async () => {
  const run = await ready()
  const keys = [await asked(run), await asked(run)]
  await beginBatch(run)
  for (const key of keys) await reply(run, key, key.id)
  const found = await Promise.all(
    Array.from({ length: 8 }, async () => {
      await sendComplete(run, ['s1'], LATER)
      return wordsFor(run, 's1')
    }),
  )
  assert.deepEqual(found.filter(one => one.length > 0), [keys.map(key => key.id)])
})

// A reply is the person's own words and may hold anything, as may the
// question they are to.
test('a held reply arrives as it was written', async () => {
  const run = await ready()
  const hostile = 'it\'s "quoted"\'; DROP TABLE held_answers; --\nAnswer: \\ ✓ \u001b[31m'
  const key = await asked(run, 's1', hostile)
  await beginBatch(run)
  assert.equal(await reply(run, key, hostile), 'held')
  const [item] = await itemsOf(run)
  assert.deepEqual(item?.kind === 'decision' ? item.held : null, { kind: 'reply', text: hostile, at: LATER, stands: true })
  await leaveBatch(run, LATER)
  assert.deepEqual(await wordsFor(run, 's1'), [hostile])
})

// Clearing asks for a settled item or a whole tier, and what was held to
// something in it must not stay behind, or be counted.
test('clearing a tier takes what is held to its decisions', async () => {
  const run = await ready()
  const session = await link(run)
  await beginBatch(run)
  await reply(run, await asked(run), 'one')
  await clearTier(run, { tier: 'session', project: ROOT, session }, 'Oct 22', 's1', LATER)
  assert.deepEqual([await run('SELECT * FROM held_answers;'), (await load(run)).batch], [[], { isOn: true, held: 0 }])
})

// Every session looks at every change, so looking must be none.
test('looking for a complete set writes nothing', async () => {
  const run = await ready()
  const scripts: string[] = []
  await completeFor(async sql => (scripts.push(sql), run(sql)))
  assert.ok(scripts.every(sql => !/BEGIN|UPDATE|CREATE|INSERT|DELETE/.test(sql)), scripts.join('\n'))
})

// A computer's clock may be set back between a question and its answer, and
// SQLite gives the number of a deleted last event to the next one.
test('neither a clock set back nor deleted events hide what came later', async () => {
  const run = await ready()
  const [late, set, gone] = [await asked(run), await asked(run), await asked(run)]
  await editDecision(run, late, { title: 'And this?', options: null }, 's1', '2999-01-01T00:00:00.000Z')
  const seen = { editedAt: '2999-01-01T00:00:00.000Z' }
  assert.equal(await giveAnswer(run, late, { kind: 'reply', text: 'after all' }, { receiver: 's1', isFromPane: false, now: LATER }, seen), 'saved')
  await beginBatch(run)
  assert.equal(await reply(run, set, 'too soon'), 'held')
  assert.equal(await reply(run, gone, 'before that'), 'held')
  // As an older version does, which knows of no held answer to let go of.
  const reopened = (key: ItemKey, at: string) =>
    run(`INSERT INTO events (project, item_id, title, session_id, at, actor, action) VALUES ('${ROOT}', '${key.id}', '?', 's1', '${at}', 'person', 'reopened');`)
  await reopened(gone, NOW)
  assert.equal((await load(run)).batch.held, 1)
  await takeBack(run, [gone])
  await run('DELETE FROM events;')
  await reopened(set, '2026-10-24T12:00:00.000Z')
  assert.equal(await leaveBatch(run, LATER), 0)
})

// Events are pruned after a month, also those of an open decision, and a held
// answer may wait longer: the rewording must not be forgotten with its event.
test('an answer held to older words does not stand again once those are pruned', async () => {
  const run = await ready()
  const key = await asked(run)
  await beginBatch(run)
  await reply(run, key, 'yes')
  await editDecision(run, key, { title: 'Delete it all?', options: null }, 's1', LATER)
  await prune(run, '2026-12-01T00:00:00.000Z', null)
  assert.deepEqual(await run("SELECT 1 FROM events WHERE action = 'edited';"), [])
  assert.deepEqual([(await load(run)).batch.held, await completeFor(run), await leaveBatch(run, LATER)], [0, [], 0])
})

// Another agent has no plugin that would notice later that nothing is left.
test('clearing the last unanswered decisions sends another agent the rest', async () => {
  const run = await ready()
  const first = await asked(run, 'mcp:S-0001')
  const { id: apart } = await linkApart(run)
  await openDecision(run, decision(apart, { sessionId: 'mcp:S-0001' }), 'agent', NOW)
  await beginBatch(run)
  assert.equal(await reply(run, first, 'one', 'mcp:S-0001'), 'held')
  await clearTier(run, { tier: 'session', project: ROOT, session: apart }, 'Oct 22', 's1', LATER)
  const [item] = await itemsOf(run)
  assert.deepEqual(item?.kind === 'decision' ? [item.held, item.answer] : null, [null, { kind: 'reply', text: 'one', at: LATER }])
})
