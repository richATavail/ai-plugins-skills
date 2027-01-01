/**
 * The store's statements on items, against the ledger's own program, which the
 * plugin's own test runner cannot reach: it answers `$.process.run` with
 * stand-ins. Run with `node --test integration/store.integration.ts` (Node
 * 23.6 or later, which runs TypeScript directly).
 */
import { assert, existsSync, holdDatabase, join, statSync, test } from 'testing'

import {
  awaitedChats,
  clearItem,
  editDecision,
  ensureProject,
  findOrCreateTopic,
  load,
  logAnswer,
  markTold,
  markChecked,
  moveItem,
  moveItemToNewSession,
  open,
  openDecision,
  refreshTickets,
  promoteDecision,
  renameSession,
  readNotes,
  reopenDecision,
  returnAnswers,
  settleDecision,
  takeAnswers,
  takeNotes,
  trackTicket,
  trackedTickets,
  untrack,
  updateTicket,
} from '../hooks/store.ts'
import type { Runner } from '../hooks/store.ts'
import type { ItemKey } from '../types'
import { LATER, NOW, ROOT, decision, freshFolder, itemsOf, link, ready, runnerOf, ticket } from './harness.ts'

// One settled item can be cleared on its own: its row and its events go,
// one note tells Claude, and the rest of its session stays. An outstanding
// item is not cleared: dropping or untracking is how one is let go.
test('clearing one settled item', async () => {
  const run = await ready()
  const session = await link(run, 's1')
  await trackTicket(run, { project: ROOT, session }, ticket('ws-c1', 'Closed one'), 'tracker', 's1', NOW)
  await trackTicket(run, { project: ROOT, session }, ticket('ws-o1', 'Open one'), 'tracker', 's1', NOW)
  await refreshTickets(run, ROOT, 'bd', [{ id: 'ws-c1', title: 'Closed one', status: 'closed', isOpen: false }], NOW)
  const resolved = await openDecision(run, decision(session, { status: 'resolved', resolution: 'x' }), 'agent', NOW)

  assert.equal(await clearItem(run, { project: ROOT, tracker: 'bd', id: 'ws-o1' }, 's2', LATER), false)
  assert.equal(await clearItem(run, { project: ROOT, tracker: 'bd', id: 'ws-c1' }, 's2', LATER), true)
  assert.equal(await clearItem(run, { project: ROOT, tracker: '', id: resolved }, 's2', LATER), true)
  assert.deepEqual((await itemsOf(run)).map(item => item.id), ['ws-o1'])
  const left = await run("SELECT item_id, action, detail FROM events WHERE item_id IN ('ws-c1', 'ws-o1') ORDER BY seq;")
  assert.deepEqual(left, [
    { item_id: 'ws-o1', action: 'tracked', detail: null },
    { item_id: 'ws-c1', action: 'cleared', detail: 'item' },
  ])
  assert.deepEqual(
    (await takeNotes(run, 's2')).map(note => [note.itemId, note.action, note.detail]),
    [
      ['ws-c1', 'cleared', 'item'],
      [resolved, 'cleared', 'item'],
    ],
  )
  assert.equal(await clearItem(run, { project: ROOT, tracker: 'bd', id: 'ws-c1' }, 's2', LATER), false)
})

// User text reaches SQL only inside a JSON literal; quotes, statement
// separators and control characters must come back byte for byte. A NUL,
// which sqlite3 would end the text at, comes back as U+FFFD with the rest
// of the text intact.
test('hostile text round-trips unchanged', async () => {
  const run = await ready()
  const session = await link(run)
  const title = `it's "quoted"; DROP TABLE items; -- \\ back\nslash\t✓ \\u0000 \u0000 end`
  await openDecision(run, decision(session, { title, options: ["a'b", 'c;d'] }), 'agent', NOW)
  const [item] = await itemsOf(run)
  assert.equal(item?.title, title.replace('\u0000', '�'))
  assert.deepEqual(item?.kind === 'decision' ? item.options : null, ["a'b", 'c;d'])
  await renameSession(run, { project: ROOT, session }, title, 's1', NOW)
  assert.equal((await load(run)).sessions[0]?.name, title.replace('\u0000', '�'))
})

// A decision's standing moves open → resolved → open, and settledAt follows
// it, since the pane groups by it.
test('a decision resolves and reopens', async () => {
  const run = await ready()
  const id = await openDecision(run, decision(await link(run)), 'agent', NOW)
  assert.match(id, /^D-[0-9A-HJKMNP-TV-Z]{4}$/)
  assert.deepEqual(await settleDecision(run, { project: ROOT, tracker: '', id }, { status: 'resolved', resolution: 'SQLite' }, 'person', 's1', LATER), { kind: 'settled' })
  let [item] = await itemsOf(run)
  assert.equal(item?.status, 'resolved')
  assert.equal(item?.settledAt, LATER)
  assert.equal(await reopenDecision(run, { project: ROOT, tracker: '', id }, 's1', LATER), true)
  ;[item] = await itemsOf(run)
  assert.deepEqual(item?.kind === 'decision' ? [item.status, item.resolution, item.settledAt] : null, ['open', null, null])
})

// Claude may name a decision that does not exist; that must be reported,
// and must leave no event behind to be told back to it.
test('settling, reopening or promoting a missing decision records nothing', async () => {
  const run = await ready()
  const key = { project: ROOT, tracker: '', id: 'D-ZZZZ' }
  assert.deepEqual(await settleDecision(run, key, { status: 'dropped', resolution: null }, 'person', 's1', NOW), { kind: 'missing' })
  assert.equal(await reopenDecision(run, key, 's1', NOW), false)
  assert.equal(await promoteDecision(run, key, 'ws-a1', 's1', NOW), false)
  assert.deepEqual(await takeNotes(run, 's1'), [])
})

/** How many events of `action` the ledger holds for the decision `id`. */
const eventsOf = async (run: Runner, id: string, action: string): Promise<number> =>
  Number((await run(`SELECT COUNT(*) AS n FROM events WHERE item_id = '${id}' AND action = '${action}';`))[0]?.n)

// Two agents, or an agent and the person, may settle one decision at once.
// The first answer must stand, since work may already rest on it, and each
// of the others must learn what it is.
test('a decision settled by many at once keeps the first answer', async () => {
  const run = await ready()
  const id = await openDecision(run, decision(await link(run)), 'agent', NOW)
  const key = { project: ROOT, tracker: '', id }
  const answers = Array.from({ length: 12 }, (_, i) => `answer ${i}, it's "mine"`)
  const outcomes = await Promise.all(
    answers.map((resolution, i) => settleDecision(run, key, { status: 'resolved', resolution }, i % 2 === 0 ? 'agent' : 'person', `s${i}`, LATER)),
  )
  const won = outcomes.findIndex(outcome => outcome.kind === 'settled')
  const [item] = await itemsOf(run)
  assert.equal(item?.kind === 'decision' ? item.resolution : null, answers[won])
  assert.equal(outcomes.filter(outcome => outcome.kind === 'settled').length, 1)
  assert.deepEqual(
    outcomes.filter((_, i) => i !== won),
    Array.from({ length: 11 }, () => ({ kind: 'already', status: 'resolved', resolution: answers[won] })),
  )
  assert.equal(await eventsOf(run, id, 'resolved'), 1)
})

// A later attempt changes nothing, not even the settled time or a note to
// tell; only reopening makes the decision one that can be settled again,
// and only a settled one can be reopened.
test('a settled decision is settled again only once reopened', async () => {
  const run = await ready()
  const id = await openDecision(run, decision(await link(run)), 'agent', NOW)
  const key = { project: ROOT, tracker: '', id }
  assert.equal(await reopenDecision(run, key, 's1', NOW), false)
  await settleDecision(run, key, { status: 'dropped', resolution: null }, 'agent', 's1', NOW)
  const before = await itemsOf(run)
  assert.deepEqual(await settleDecision(run, key, { status: 'resolved', resolution: 'JSON' }, 'person', 's1', LATER), {
    kind: 'already',
    status: 'dropped',
    resolution: null,
  })
  assert.deepEqual(await itemsOf(run), before)
  assert.deepEqual(await takeNotes(run, 's1'), [])

  assert.equal(await reopenDecision(run, key, 's1', LATER), true)
  assert.deepEqual(await settleDecision(run, key, { status: 'resolved', resolution: 'JSON' }, 'agent', 's1', LATER), { kind: 'settled' })
  assert.deepEqual((await takeNotes(run, 's1')).map(note => note.action), ['reopened'])
})

// The words may have come to mean the opposite: "yes" to the old question is
// not "yes" to the new one.
test('a decision reworded since the person read it is not settled by them', async () => {
  const run = await ready()
  const id = await openDecision(run, decision(await link(run)), 'agent', NOW)
  const key = { project: ROOT, tracker: '', id }
  await editDecision(run, key, { title: 'Which store not?', options: null }, 's1', LATER)
  const before = await itemsOf(run)
  const settlement = { status: 'resolved', resolution: 'JSON' } as const
  assert.deepEqual(await settleDecision(run, key, settlement, 'person', 's1', LATER, { editedAt: null }), { kind: 'reworded' })
  assert.deepEqual(await itemsOf(run), before)
  assert.equal(await eventsOf(run, id, 'resolved'), 0)

  // As it stands now they have read it, and an agent is not asked.
  assert.deepEqual(await settleDecision(run, key, settlement, 'person', 's1', LATER, { editedAt: LATER }), { kind: 'settled' })
  await reopenDecision(run, key, 's1', LATER)
  assert.deepEqual(await settleDecision(run, key, settlement, 'agent', 's1', LATER), { kind: 'settled' })
  // One settled meanwhile is said to be, reworded or not.
  assert.deepEqual(await settleDecision(run, key, settlement, 'person', 's1', LATER, { editedAt: null }), { kind: 'already', ...settlement })
})

// The pane may promote a decision it last read as open after another
// session settled it: the bead is recorded and the answer kept.
test('promoting a decision leaves its standing alone', async () => {
  const run = await ready()
  const id = await openDecision(run, decision(await link(run)), 'agent', NOW)
  const key = { project: ROOT, tracker: '', id }
  await settleDecision(run, key, { status: 'resolved', resolution: 'SQLite' }, 'agent', 's2', NOW)
  assert.equal(await promoteDecision(run, key, 'ws-a1', 's1', LATER), true)
  const [item] = await itemsOf(run)
  assert.deepEqual(item?.kind === 'decision' ? [item.status, item.resolution, item.settledAt, item.promotedTo] : null, ['resolved', 'SQLite', NOW, 'ws-a1'])
  assert.deepEqual(await takeNotes(run, 's1'), [{ tracker: '', itemId: id, title: 'Which store?', action: 'promoted', detail: 'ws-a1' }])
})

// Another agent may be away when its item is cleared, and the item's events
// go with it: it must still learn how the person settled its decision, unless
// it was told, and Claude has no part in it.
test('clearing another agent’s item leaves it word of how that was settled', async () => {
  const run = await ready()
  const session = await link(run, 'mcp:S-0009')
  const clearedOne = async (title: string, isTold: boolean) => {
    const id = await openDecision(run, decision(session, { title, sessionId: 'mcp:S-0009' }), 'agent', NOW)
    const key = { project: ROOT, tracker: '', id }
    await logAnswer(run, key, { kind: 'option', option: 'JSON' }, 'mcp:S-0009', NOW)
    await settleDecision(run, key, { status: 'resolved', resolution: 'SQLite' }, 'person', 'mcp:S-0009', NOW)
    if (isTold) await takeNotes(run, 'mcp:S-0009')
    assert.equal(await clearItem(run, key, 's1', LATER), true)
    return id
  }
  const told = await clearedOne('Told', true)
  const untold = await clearedOne("Which 'store'?", false)
  const word = (id: string, title: string, outcome: unknown) => ({
    tracker: '',
    itemId: id,
    title,
    action: 'cleared',
    detail: JSON.stringify({ tier: 'item', items: [{ tracker: '', id, title, untold: outcome }] }),
  })
  assert.deepEqual(await takeNotes(run, 'mcp:S-0009'), [
    word(told, 'Told', null),
    word(untold, "Which 'store'?", { action: 'resolved', detail: 'SQLite' }),
  ])
  assert.deepEqual(await takeNotes(run, 's1'), [])
  assert.deepEqual(await itemsOf(run), [])
})

/** An answer the person gave outside Claude Code, waiting for the chat `raiser`. */
const givenOutside = (run: Runner, id: string, detail: string, raiser = 's1', at = NOW, action = 'answered') =>
  run(`INSERT INTO events (project, item_id, title, session_id, at, actor, action, detail)
VALUES ('${ROOT}', '${id}', 'Which store?', '${raiser}', '${at}', 'person', '${action}', '${detail}');`)

/** What is taken for a chat that was carried on from none, each as an ID and words. */
const taken = async (run: Runner, chat = 's1') =>
  (await takeAnswers(run, [chat])).map(({ key, said }) => [key.id, said.kind === 'option' ? said.option : said.text])

// The person may answer again before Claude has been sent the first, and that
// one is no longer what they say.
test('of the answers that wait, the last to each decision is taken, once', async () => {
  const run = await ready()
  const session = await link(run)
  const [first, second] = [await openDecision(run, decision(session), 'agent', NOW), await openDecision(run, decision(session), 'agent', NOW)]
  await givenOutside(run, first, 'SQLite')
  await givenOutside(run, second, 'neither', 's1', NOW, 'replied')
  await givenOutside(run, first, 'JSON')
  assert.deepEqual([await taken(run), await taken(run)], [[[second, 'neither'], [first, 'JSON']], []])
  assert.deepEqual(await run('SELECT 1 FROM events WHERE delivered = 0 AND actor = \'person\';'), [])
})

// Claude must not be sent an answer to a question since reworded, put aside
// or settled; and one that the pane sent itself has reached it.
test('an answer that does not stand is not taken', async () => {
  const run = await ready()
  const session = await link(run)
  const make = async () => ({ project: ROOT, tracker: '', id: await openDecision(run, decision(session), 'agent', NOW) })
  const edited = await make()
  await givenOutside(run, edited.id, 'JSON')
  await editDecision(run, edited, { title: 'Now?', options: null }, 's1', NOW)
  const settled = await make()
  await givenOutside(run, settled.id, 'JSON')
  await settleDecision(run, settled, { status: 'resolved', resolution: 'JSON' }, 'person', 's1', NOW)
  await reopenDecision(run, settled, 's1', NOW)
  const sent = await make()
  await givenOutside(run, sent.id, 'JSON')
  await logAnswer(run, sent, { kind: 'option', option: 'SQLite' }, 's1', NOW)
  assert.deepEqual(await taken(run), [])
  // The person's other changes are left for what tells of them.
  assert.deepEqual((await takeNotes(run, 's1')).map(note => note.action), ['resolved', 'reopened'])
})

// An answer belongs to the chat that asked, under whichever ID it goes on.
test('an answer is taken for the chats asked for, and no other', async () => {
  const run = await ready()
  const id = await openDecision(run, decision(await link(run)), 'agent', NOW)
  await givenOutside(run, id, 'JSON')
  assert.deepEqual([await awaitedChats(run), await takeAnswers(run, ['s2'])], [['s1'], []])
  assert.equal((await takeAnswers(run, ['s2', 's1']))[0]?.key.id, id)
  assert.deepEqual(await awaitedChats(run), [])
})

// The answer never reached Claude, so it must be there for the next try.
test('an answer returned is taken again', async () => {
  const run = await ready()
  const id = await openDecision(run, decision(await link(run)), 'agent', NOW)
  await givenOutside(run, id, 'JSON')
  const found = await takeAnswers(run, ['s1'])
  await returnAnswers(run, found.map(({ mark }) => mark))
  assert.deepEqual(await taken(run), [[id, 'JSON']])
})

// An editor may reopen a chat that also runs in a terminal. Each process looks
// at the same moment, as the same write tells them to.
test('of many processes taking one answer, one gets it', async () => {
  const run = await ready()
  const id = await openDecision(run, decision(await link(run)), 'agent', NOW)
  await givenOutside(run, id, 'JSON')
  const found = await Promise.all(Array.from({ length: 8 }, () => taken(run)))
  assert.deepEqual(found.filter(one => one.length > 0), [[[id, 'JSON']]])
})

// Every session looks at every change, and a write would be one more change
// for each of the others to look at, without end.
test('looking for an answer when there is none writes nothing', async () => {
  const run = await ready()
  await openDecision(run, decision(await link(run)), 'agent', NOW)
  const scripts: string[] = []
  assert.deepEqual(await awaitedChats(async sql => (scripts.push(sql), run(sql))), [])
  assert.ok(scripts.every(sql => !/BEGIN|UPDATE|CREATE/.test(sql)), scripts.join('\n'))
})

// An answer from the pane reads the changes before it is sent and marks them
// after, and the person may make another in between: that one is still to be
// told, and other sessions' are not this one's to mark.
test('marking changes told takes only those read, of that session', async () => {
  const run = await ready()
  const session = await link(run)
  const open = async (sessionId: string) => ({ project: ROOT, tracker: '', id: await openDecision(run, decision(session, { sessionId }), 'agent', NOW) })
  const [first, second, other] = [await open('s1'), await open('s1'), await open('s2')]
  const settleBy = (key: ItemKey, sessionId: string) =>
    settleDecision(run, key, { status: 'dropped', resolution: null }, 'person', sessionId, NOW)
  await settleBy(other, 's2')
  await settleBy(first, 's1')
  const waiting = await readNotes(run, 's1')
  assert.deepEqual(waiting.notes.map(note => note.itemId), [first.id])
  await settleBy(second, 's1')
  await markTold(run, 's1', waiting.read)
  assert.deepEqual((await takeNotes(run, 's1')).map(note => note.itemId), [second.id])
  assert.deepEqual((await takeNotes(run, 's2')).map(note => note.itemId), [other.id])
  assert.deepEqual(await readNotes(run, 's1'), { notes: [], read: [] })
})

// SQLite gives a deleted last event's number to the next one. A clear made while
// the answer waits writes its own event under a number already read, which must
// not pass for the one that was told.
test('a clear made since the changes were read is still to be told', async () => {
  const run = await ready()
  const session = await link(run)
  const drop = async (title: string) => {
    const key = { project: ROOT, tracker: '', id: await openDecision(run, decision(session, { title }), 'agent', NOW) }
    await settleDecision(run, key, { status: 'dropped', resolution: null }, 'person', 's1', NOW)
    return key
  }
  const cleared = await drop('Cleared')
  const { read } = await readNotes(run, 's1')
  await clearItem(run, cleared, 's1', LATER)
  await drop('Next')
  // The clear's event is given the very number read, as a larger clear would give it.
  await run(`UPDATE events SET seq = -seq; UPDATE events SET seq = ${read[0]?.seq} WHERE action = 'cleared';`)
  await markTold(run, 's1', read)
  assert.deepEqual((await takeNotes(run, 's1')).map(note => note.action).sort(), ['cleared', 'dropped'])
})

// What the agent is left must be how the decision stood when it was cleared. The
// person's own settling may have been undone since, and another chat's is no
// word of theirs.
test('word of a cleared decision does not repeat a settling undone since', async () => {
  const run = await ready()
  const session = await link(run, 'mcp:S-0009')
  const id = await openDecision(run, decision(session, { sessionId: 'mcp:S-0009' }), 'agent', NOW)
  const key = { project: ROOT, tracker: '', id }
  await settleDecision(run, key, { status: 'resolved', resolution: 'SQLite' }, 'person', 'mcp:S-0009', NOW)
  await reopenDecision(run, key, 'mcp:S-0009', NOW)
  // As a plugin from before other agents writes the person's settling: told to its own session.
  await settleDecision(run, key, { status: 'resolved', resolution: 'JSON' }, 'person', 's2', NOW)
  await clearItem(run, key, 's1', LATER)
  const word = (await takeNotes(run, 'mcp:S-0009')).at(-1)
  assert.deepEqual(JSON.parse(word?.detail ?? ''), { tier: 'item', items: [{ tracker: '', id, title: 'Which store?', untold: null }] })
})

// The same ticket may be tracked again after the person untracked it, and that
// one cleared, before the agent that had it looks: it must still hear that its
// own is gone.
test('clearing a ticket tracked again keeps word of its untracking', async () => {
  const run = await ready()
  const session = await link(run, 'mcp:S-0009')
  const key = { project: ROOT, tracker: 'jira', id: 'PROJ-1' }
  const track = (raiser: string) =>
    trackTicket(run, { project: ROOT, session }, ticket('PROJ-1', 'Fix login', { tracker: 'jira', isOpen: false }), 'agent', raiser, NOW)
  await track('mcp:S-0009')
  await untrack(run, key, 'Fix login', 'mcp:S-0009', NOW)
  await track('s1')
  await clearItem(run, key, 's1', LATER)
  assert.deepEqual((await takeNotes(run, 'mcp:S-0009')).map(note => note.action), ['untracked'])
})

// The person answers what they read. An agent may reword its decision between
// the pane's last look and the press, and the answer would then be to a
// question they have not seen.
test('an answer to wording changed since is not saved', async () => {
  const run = await ready()
  const id = await openDecision(run, decision(await link(run)), 'agent', NOW)
  const key = { project: ROOT, tracker: '', id }
  const answer = { kind: 'option', option: 'SQLite' } as const
  await editDecision(run, key, { title: 'Delete the old store?', options: ['Yes', 'No'] }, 's1', LATER)
  assert.equal(await logAnswer(run, key, answer, 's1', LATER, { editedAt: null }), false)
  assert.equal(await logAnswer(run, key, answer, 's1', LATER, { editedAt: NOW }), false)
  assert.equal(await logAnswer(run, key, answer, 's1', LATER, { editedAt: LATER }), true)
  // The record of an edit may be pruned once the pane has read it.
  await run('DELETE FROM events;')
  assert.equal(await logAnswer(run, key, answer, 's1', LATER, { editedAt: LATER }), true)
})

// What was written in a dialog in place of picking is read back with the
// decision, which it does not settle. Claude has it from the dialog, so it does
// not wait to be sent, nor is it told as a note; and it fills the set.
test('a question opened with what the person wrote of it', async () => {
  const run = await ready()
  const session = await link(run)
  const words = "neither: it's 'both'\nfor now"
  const key = { project: ROOT, tracker: '', id: await openDecision(run, decision(session, { said: words }), 'agent', NOW) }
  let [item] = await itemsOf(run)
  assert.equal(item?.status, 'open')
  assert.deepEqual(item?.kind === 'decision' ? item.answer : undefined, { kind: 'reply', text: words, at: NOW })
  assert.deepEqual(await takeAnswers(run, ['s1']), [])
  assert.deepEqual(await takeNotes(run, 's1'), [])
  const events = await run('SELECT actor, action, delivered FROM events ORDER BY seq;')
  assert.deepEqual(events.slice(-2), [{ actor: 'agent', action: 'opened', delivered: 0 }, { actor: 'person', action: 'replied', delivered: 1 }])

  await settleDecision(run, key, { status: 'resolved', resolution: 'both' }, 'agent', 's1', LATER)
  ;[item] = await itemsOf(run)
  assert.equal(item?.kind === 'decision' ? item.resolution : undefined, 'both')
})

// An answer sent from the pane, an option or a reply with hostile text, is
// shown, the latest one, while the decision is open; it is never told to Claude again as a note, since it
// reached Claude as a prompt; and a settled or missing decision takes none.
test('answers are recorded, the latest shown while open, never as notes', async () => {
  const run = await ready()
  const id = await openDecision(run, decision(await link(run)), 'agent', NOW)
  assert.equal(await logAnswer(run, { project: ROOT, tracker: '', id }, { kind: 'option', option: 'JSON' }, 's1', NOW), true)
  let [item] = await itemsOf(run)
  assert.deepEqual(item?.kind === 'decision' ? item.answer : undefined, { kind: 'option', option: 'JSON', at: NOW })
  const reply = "neither: it's 'both'\nfor now"
  assert.equal(await logAnswer(run, { project: ROOT, tracker: '', id }, { kind: 'reply', text: reply }, 's1', LATER), true)
  ;[item] = await itemsOf(run)
  assert.deepEqual(item?.kind === 'decision' ? item.answer : undefined, { kind: 'reply', text: reply, at: LATER })
  assert.equal(item?.status, 'open')
  assert.deepEqual(await takeNotes(run, 's1'), [])

  await settleDecision(run, { project: ROOT, tracker: '', id }, { status: 'resolved', resolution: 'JSON' }, 'agent', 's1', LATER)
  ;[item] = await itemsOf(run)
  assert.deepEqual(item?.kind === 'decision' ? item.answer : undefined, null)
  assert.equal(await logAnswer(run, { project: ROOT, tracker: '', id }, { kind: 'option', option: 'SQLite' }, 's1', LATER), false)
  assert.equal(await logAnswer(run, { project: ROOT, tracker: '', id: 'D-ZZZZ' }, { kind: 'option', option: 'SQLite' }, 's1', LATER), false)
})

// Reopening puts aside what the decision was settled with, the answer that
// led to it included: told again, it would settle at once what the person has
// just reopened.
test('an answer from before a reopening no longer counts', async () => {
  const run = await ready()
  const id = await openDecision(run, decision(await link(run)), 'agent', NOW)
  const key = { project: ROOT, tracker: '', id }
  const answer = async () => {
    const [item] = await itemsOf(run)
    return item?.kind === 'decision' ? item.answer : undefined
  }
  await logAnswer(run, key, { kind: 'option', option: 'SQLite' }, 's1', NOW)
  await settleDecision(run, key, { status: 'resolved', resolution: 'SQLite' }, 'agent', 's1', NOW)
  await reopenDecision(run, key, 's1', LATER)
  assert.equal(await answer(), null)
  await logAnswer(run, key, { kind: 'option', option: 'JSON' }, 's1', LATER)
  assert.deepEqual(await answer(), { kind: 'option', option: 'JSON', at: LATER })
})

// An edit keeps the ID and keeps the old wording in its event; an answer
// sent before it is superseded, one sent after it is shown; a settled,
// missing or no-op edit changes nothing.
test('an open decision is edited in place', async () => {
  const run = await ready()
  const session = await link(run)
  const id = await openDecision(run, decision(session, { title: 'Which store?', options: ['SQLite', 'JSON'] }), 'agent', NOW)
  const key = { project: ROOT, tracker: '', id }
  await logAnswer(run, key, { kind: 'option', option: 'JSON' }, 's1', NOW)

  assert.equal(await editDecision(run, key, { title: "Which store, 'now'?", options: null }, 's1', LATER), 'edited')
  let item = (await load(run)).items.find(one => one.id === id)
  assert.equal(item?.kind, 'decision')
  if (item?.kind !== 'decision') return
  assert.equal(item.title, "Which store, 'now'?")
  assert.deepEqual(item.options, ['SQLite', 'JSON'])
  assert.equal(item.editedAt, LATER)
  assert.equal(item.answer, null)
  const [event] = await run(`SELECT title, actor, detail FROM events WHERE item_id = '${id}' AND action = 'edited';`)
  assert.deepEqual(event, {
    title: "Which store, 'now'?",
    actor: 'agent',
    detail: JSON.stringify({ title: 'Which store?', options: ['SQLite', 'JSON'] }),
  })

  assert.equal(await editDecision(run, key, { title: null, options: [] }, 's1', LATER), 'edited')
  assert.equal(await editDecision(run, key, { title: "Which store, 'now'?", options: [] }, 's1', LATER), 'unchanged')
  await logAnswer(run, key, { kind: 'reply', text: 'sideways' }, 's1', LATER)
  item = (await load(run)).items.find(one => one.id === id)
  assert.deepEqual(item?.kind === 'decision' ? [item.options, item.answer?.kind] : null, [[], 'reply'])

  assert.equal(await editDecision(run, { project: ROOT, tracker: '', id: 'D-ZZZZ' }, { title: 'x', options: null }, 's1', LATER), 'missing')
  await settleDecision(run, key, { status: 'resolved', resolution: 'x' }, 'agent', 's1', LATER)
  assert.equal(await editDecision(run, key, { title: 'x', options: null }, 's1', LATER), 'settled')
  assert.equal((await run(`SELECT 1 FROM events WHERE item_id = '${id}' AND action = 'edited';`)).length, 2)
})

// Beads keep bd's status; a bead bd no longer finds becomes gone and stops
// being asked about. A bead is tracked once per project, in the ledger
// session that first captured it.
test('beads are tracked once and refreshed from bd', async () => {
  const run = await ready()
  const first = { project: ROOT, session: await link(run, 's1') }
  const second = { project: ROOT, session: await link(run, 's2') }
  await trackTicket(run, first, ticket('ws-a1', 'First'), 'tracker', 's1', NOW)
  await trackTicket(run, second, ticket('ws-a1', 'Duplicate'), 'tracker', 's2', NOW)
  await trackTicket(run, first, ticket('ws-b2.1', 'Child'), 'tracker', 's1', NOW)
  await refreshTickets(
    run,
    ROOT,
    'bd',
    [
      { id: 'ws-a1', title: 'First, renamed', status: 'closed', isOpen: false },
      { id: 'ws-b2.1', title: null, status: 'gone', isOpen: false },
    ],
    LATER,
  )
  const items = await itemsOf(run)
  const tracked = items.find(item => item.id === 'ws-a1')
  assert.equal(items.length, 2)
  assert.equal(tracked?.title, 'First, renamed')
  assert.equal(tracked?.ledgerSession, first.session)
  assert.equal(tracked?.settledAt, LATER)
  assert.deepEqual(tracked?.kind === 'ticket' ? [tracked.tracker, tracked.reportedAt, tracked.checkedAt] : null, ['bd', LATER, LATER])
  const missing = items.find(item => item.id === 'ws-b2.1')
  assert.deepEqual([missing?.status, missing?.title, missing?.settledAt], ['gone', 'Child', LATER])
  assert.deepEqual(await trackedTickets(run, ROOT, 'bd'), ['ws-a1'])
})

// Only the person's changes are told to Claude, only in the session they
// were made in, and each only once.
test('notes are the person’s, per session, delivered once', async () => {
  const run = await ready()
  const session = await link(run)
  const id = await openDecision(run, decision(session), 'agent', NOW)
  await settleDecision(run, { project: ROOT, tracker: '', id }, { status: 'resolved', resolution: 'SQLite' }, 'person', 's1', NOW)
  await trackTicket(run, { project: ROOT, session }, ticket('ws-c3', 'Bead'), 'tracker', 's1', NOW)
  await untrack(run, { project: ROOT, tracker: 'bd', id: 'ws-c3' }, 'Bead', 's2', NOW)
  assert.deepEqual(await takeNotes(run, 's1'), [{ tracker: '', itemId: id, title: 'Which store?', action: 'resolved', detail: 'SQLite' }])
  assert.deepEqual(await takeNotes(run, 's1'), [])
  assert.deepEqual(await takeNotes(run, 's2'), [{ tracker: 'bd', itemId: 'ws-c3', title: 'Bead', action: 'untracked', detail: null }])
  assert.equal((await itemsOf(run)).length, 1)
})

// Moving an item changes only where it is filed: who recorded it and when
// stay, so it still reads as carried over where it was. The move waits as
// a note naming the target and its topic; a move to where it already is,
// or out of its project, writes nothing.
test('an item moves into another session, keeping who recorded it', async () => {
  const run = await ready()
  const from = await link(run, 's1')
  const parser = await findOrCreateTopic(run, ROOT, 'Parser', 's0', NOW)
  const into = await link(run, 's2', parser.id)
  const id = await openDecision(run, decision(from, { sessionId: 's1' }), 'agent', NOW)

  assert.equal(await moveItem(run, { project: ROOT, tracker: '', id }, { project: ROOT, session: into }, 's3', LATER), true)
  const moved = (await itemsOf(run)).find(item => item.id === id)
  assert.equal(moved?.ledgerSession, into)
  assert.equal(moved?.sessionId, 's1')
  assert.equal(moved?.source, 'tool')
  assert.equal(moved?.createdAt, NOW)
  assert.equal(moved?.updatedAt, LATER)
  const notes = await takeNotes(run, 's3')
  assert.deepEqual(notes, [{ tracker: '', itemId: id, title: 'Which store?', action: 'moved', detail: `${into} (Oct 22) in topic "Parser"` }])

  assert.equal(await moveItem(run, { project: ROOT, tracker: '', id }, { project: ROOT, session: into }, 's3', LATER), false)
  assert.equal(await moveItem(run, { project: ROOT, tracker: '', id }, { project: '/work/other', session: from }, 's3', LATER), false)
  assert.equal(await moveItem(run, { project: ROOT, tracker: '', id }, { project: ROOT, session: 'S-NONE' }, 's3', LATER), false)
  assert.deepEqual(await takeNotes(run, 's3'), [])
  assert.equal((await itemsOf(run)).find(item => item.id === id)?.ledgerSession, into)
})

// Two trackers may name a ticket alike in one project. They are two tickets:
// what is done to one must reach neither the other's row nor its events, or
// clearing a finished issue would take an open one with it.
test('one ID in two trackers is two tickets, each acted on alone', async () => {
  const run = await ready()
  const session = await link(run, 's1')
  const key = { project: ROOT, session }
  const into = await link(run, 's2')
  const jira = { project: ROOT, tracker: 'jira', id: 'X-1' }
  /** What the ledger holds of the ticket named `X-1` in `azure`: its row and its events. */
  const azure = async () => [
    (await itemsOf(run)).find(item => item.tracker === 'azure'),
    await run("SELECT seq, action FROM events WHERE tracker = 'azure' ORDER BY seq;"),
  ]
  // Whether it was tracked by this call is what tells a caller its fields were written.
  const isNew = await trackTicket(run, key, ticket('X-1', 'In Jira', { tracker: 'jira', status: 'To Do', isChecked: false, url: 'https://jira.test/X-1', source: 'tool' }), 'agent', 's1', NOW)
  await trackTicket(run, key, ticket('X-1', 'In Azure', { tracker: 'azure', status: 'Done', isOpen: false, source: 'tool' }), 'agent', 's1', NOW)
  assert.equal(isNew, true)
  const both = await itemsOf(run)
  assert.deepEqual(both.map(item => `${item.tracker} ${item.title}`).sort(), ['azure In Azure', 'jira In Jira'])
  assert.deepEqual(both.find(item => item.tracker === 'jira'), {
    ...jira, ledgerSession: session, kind: 'ticket', title: 'In Jira', status: 'To Do', url: 'https://jira.test/X-1', source: 'tool',
    sessionId: 's1', createdAt: NOW, updatedAt: NOW, settledAt: null, reportedAt: NOW, checkedAt: null,
  })
  const untouched = await azure()

  // Tracked again, a ticket stays as and where it was, and nothing is logged.
  const eventsBefore = await run('SELECT * FROM events ORDER BY seq;')
  assert.equal(await trackTicket(run, { project: ROOT, session: into }, ticket('X-1', 'Again', { tracker: 'jira' }), 'agent', 's2', LATER), false)
  assert.deepEqual(await itemsOf(run), both)
  assert.deepEqual(await run('SELECT * FROM events ORDER BY seq;'), eventsBefore)

  assert.equal(await moveItem(run, jira, { project: ROOT, session: into }, 's1', LATER), true)
  assert.deepEqual(await azure(), untouched)
  await refreshTickets(run, ROOT, 'jira', [{ id: 'X-1', title: null, status: 'Done', isOpen: false }], LATER)
  assert.deepEqual(await azure(), untouched)
  assert.deepEqual(await trackedTickets(run, ROOT, 'jira'), ['X-1'])
  assert.equal(await clearItem(run, jira, 's1', LATER), true)
  assert.deepEqual(await azure(), untouched)
  await trackTicket(run, key, ticket('X-1', 'In Jira', { tracker: 'jira' }), 'agent', 's1', LATER)
  await untrack(run, jira, 'In Jira', 's1', LATER)
  assert.deepEqual(await azure(), untouched)
  assert.equal((await itemsOf(run)).length, 1)
})

// A failed check says only that the tracker was asked: a status moved, dated
// or settled by it would pass for the tracker's answer. The other tracker's
// ticket of the same ID, and a bead not named, were not asked about.
test('a check that failed is noted and changes nothing else', async () => {
  const run = await ready()
  const session = await link(run, 's1')
  for (const tracker of ['jira', 'azure']) {
    await trackTicket(run, { project: ROOT, session }, ticket('X-1', `In ${tracker}`, { tracker, isChecked: false }), 'agent', 's1', NOW)
  }
  const before = await itemsOf(run)

  await markChecked(run, [], LATER)
  assert.deepEqual(await itemsOf(run), before)
  await markChecked(run, [{ project: ROOT, tracker: 'jira', id: 'X-1' }], LATER)
  assert.deepEqual(
    await itemsOf(run),
    before.map(item => (item.tracker === 'jira' ? { ...item, checkedAt: LATER } : item)),
  )
})

// The new session is made for the one ticket named: a second of the same ID
// must not be carried along with it.
test('one of two tickets sharing an ID moves to a new session alone', async () => {
  const run = await ready()
  const session = await link(run, 's1')
  for (const tracker of ['jira', 'azure']) {
    await trackTicket(run, { project: ROOT, session }, ticket('X-1', `In ${tracker}`, { tracker }), 'agent', 's1', NOW)
  }
  const azure = async () => (await itemsOf(run)).find(item => item.tracker === 'azure')
  const untouched = await azure()

  const made = await moveItemToNewSession(run, { project: ROOT, tracker: 'jira', id: 'X-1' }, null, 'Oct 23 · In jira', 's3', LATER)
  assert.notEqual(made, null)
  assert.equal((await itemsOf(run)).find(item => item.tracker === 'jira')?.ledgerSession, made)
  assert.deepEqual(await azure(), untouched)
  assert.deepEqual((await takeNotes(run, 's3')).map(note => [note.tracker, note.itemId, note.action]), [['jira', 'X-1', 'moved']])
})

// An update changes only what it is given, on the one ticket it names, and
// leaves the ticket where it is filed. Only a status is dated anew: a
// title, a link or a standing says nothing of how fresh the word there is.
test('a ticket is updated by the fields given', async () => {
  const run = await ready()
  const session = await link(run, 's1')
  const key = { project: ROOT, tracker: 'jira', id: 'X-1' }
  for (const tracker of ['jira', 'azure']) {
    await trackTicket(run, { project: ROOT, session }, ticket('X-1', 'First', { tracker, status: 'To Do', isChecked: false }), 'agent', 's1', NOW)
  }
  const jira = async () => (await itemsOf(run)).find(item => item.tracker === 'jira')
  const azure = async () => (await itemsOf(run)).find(item => item.tracker === 'azure')
  const [before, untouched] = [await jira(), await azure()]
  const LAST = '2026-10-24T12:00:00.000Z'

  const title = "it's; DROP TABLE items; --"
  assert.equal(await updateTicket(run, key, { title, url: 'https://jira.test/X-1' }, 'agent', 's2', LATER), true)
  assert.deepEqual(await jira(), { ...before, title, url: 'https://jira.test/X-1', updatedAt: LATER })

  assert.equal(await updateTicket(run, key, { status: 'In Review' }, 'agent', 's2', LATER), true)
  let now = await jira()
  assert.deepEqual(now?.kind === 'ticket' ? [now.status, now.title, now.settledAt, now.reportedAt, now.checkedAt] : null, [
    'In Review', title, null, LATER, null,
  ])

  assert.equal(await updateTicket(run, key, { isOpen: false }, 'agent', 's2', LATER), true)
  assert.equal(await updateTicket(run, key, { status: 'Done', isOpen: false }, 'agent', 's2', LAST), true)
  now = await jira()
  assert.deepEqual(now?.kind === 'ticket' ? [now.status, now.settledAt, now.reportedAt] : null, ['Done', LATER, LAST])
  const AFTER = '2026-10-25T12:00:00.000Z'
  assert.equal(await updateTicket(run, key, { isOpen: true }, 'agent', 's2', AFTER), true)
  now = await jira()
  assert.deepEqual(now?.kind === 'ticket' ? [now.status, now.reportedAt] : null, ['Done', LAST])
  assert.equal((await jira())?.settledAt, null)
  assert.equal((await jira())?.ledgerSession, session)

  assert.deepEqual(await azure(), untouched)
  const events = await run("SELECT tracker, title, actor, action, detail FROM events WHERE action <> 'tracked' ORDER BY seq;")
  assert.deepEqual(events, [
    { tracker: 'jira', title, actor: 'agent', action: 'edited', detail: null },
    { tracker: 'jira', title, actor: 'agent', action: 'refreshed', detail: 'In Review' },
    { tracker: 'jira', title, actor: 'agent', action: 'resolved', detail: null },
    { tracker: 'jira', title, actor: 'agent', action: 'refreshed', detail: 'Done' },
    { tracker: 'jira', title, actor: 'agent', action: 'reopened', detail: null },
  ])
  assert.deepEqual(await takeNotes(run, 's2'), [])
})

// With no word to date, the day shown is that of the standing itself.
test('a standing is dated anew only where no status was reported', async () => {
  const run = await ready()
  const session = await link(run, 's1')
  for (const [id, status] of [['X-1', 'To Do'], ['X-2', '']] as const) {
    await trackTicket(run, { project: ROOT, session }, ticket(id, id, { tracker: 'jira', status, isChecked: false }), 'agent', 's1', NOW)
    await updateTicket(run, { project: ROOT, tracker: 'jira', id }, { isOpen: false }, 'person', 's1', LATER)
  }
  const reported = (await itemsOf(run)).map(item => (item.kind === 'ticket' ? [item.id, item.reportedAt, item.settledAt] : null))
  assert.deepEqual(reported, [['X-1', NOW, LATER], ['X-2', LATER, LATER]])
})

// Claude may update a ticket that is not there, or name a decision's ID: it
// must hear so, and nothing may be written. The person's own marking waits
// as a note, as every change they make does.
test('updating a missing ticket reports false; the person’s marking is told', async () => {
  const run = await ready()
  const session = await link(run, 's1')
  const id = await openDecision(run, decision(session), 'agent', NOW)
  await trackTicket(run, { project: ROOT, session }, ticket('X-1', 'First', { tracker: 'jira' }), 'agent', 's1', NOW)
  assert.equal(await updateTicket(run, { project: ROOT, tracker: 'azure', id: 'X-1' }, { title: 'x' }, 'person', 's1', LATER), false)
  assert.equal(await updateTicket(run, { project: ROOT, tracker: '', id }, { title: 'x' }, 'person', 's1', LATER), false)
  assert.deepEqual(await takeNotes(run, 's1'), [])

  const key = { project: ROOT, tracker: 'jira', id: 'X-1' }
  assert.equal(await updateTicket(run, key, { isOpen: false }, 'person', 's1', LATER), true)
  assert.deepEqual(await takeNotes(run, 's1'), [{ tracker: 'jira', itemId: 'X-1', title: 'First', action: 'resolved', detail: null }])

  // Marked done where a parallel session already had: nothing changed, so
  // there is nothing to tell.
  const logged = await run('SELECT * FROM events WHERE seq > 0 ORDER BY seq;')
  assert.equal(await updateTicket(run, key, { isOpen: false }, 'person', 's1', LATER), true)
  assert.deepEqual(await run('SELECT * FROM events WHERE seq > 0 ORDER BY seq;'), logged)
  assert.deepEqual(await takeNotes(run, 's1'), [])
})

// An open pane learns of another tool's writes from the size and modified
// time of the database and its -wal file. That holds only if every write
// moves one of them and a read moves neither, with or without another
// connection open, which decides what SQLite does with the -wal file. An
// empty -wal file counts as none, since a read may make one.
test('writes show on the ledger’s files, and reads do not', async () => {
  const db = join(freshFolder(), 'ledger.db')
  const run = runnerOf(db)
  await open(run)
  await ensureProject(run, ROOT, null, NOW)
  const session = await link(run)
  const look = (): string =>
    [db, `${db}-wal`].map(path => (existsSync(path) && statSync(path).size > 0 ? `${statSync(path).size}:${statSync(path).mtimeMs}` : 'none')).join(' ')

  const check = async (): Promise<void> => {
    const before = look()
    await load(run)
    await open(run)
    assert.equal(look(), before)
    const id = await openDecision(run, decision(session), 'agent', NOW)
    const opened = look()
    assert.notEqual(opened, before)
    await settleDecision(run, { project: ROOT, tracker: '', id }, { status: 'dropped', resolution: null }, 'agent', 's1', NOW)
    assert.notEqual(look(), opened)
  }
  await check()

  const other = holdDatabase(db, 'BEGIN; SELECT COUNT(*) FROM items;')
  await check()
  other.close()
})
