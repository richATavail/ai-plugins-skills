import { describe, expect, test } from 'claude-code/testing'
import type { Engine } from 'claude-code/testing'
import type { On } from 'claude-code'

/**
 * The hooks' wiring, with `sqlite3` and `bd` stood in for: the scripts the
 * hooks send are recorded rather than run, so these tests check what is
 * written and when, not SQL behavior, which `integration/` checks against
 * a real `sqlite3`.
 */

const ROOT = '/work/repo'
const TOOL = 'mcp__ledger-pane__record_decision'
const QUERY_TOOL = 'mcp__ledger-pane__query_ledger'

const PANE = {
  plugin: 'ledger-pane',
  component: 'Pane',
  requestId: 'ledger',
  surface: 'terminal',
  props: {
    title: 'Ledger',
    isFocused: true,
    bodyColumns: 80,
    placement: 'dock',
    scroll: { offset: 0, bodyRows: 30 },
    view: {},
  },
} as const

/** Whether the ledger's pane is up, and the background each open asked for: undefined for opaque. */
type PaneSurface = { isUp: boolean; painted: (string | undefined)[] }

/** What the stood-in tools were asked: each SQL script, and each `bd` argv. */
type Calls = { sql: string[]; bd: { argv: readonly string[]; cwd: string | undefined }[] }

/**
 * Stands the session, `sqlite3` and `bd` in. `sqlite` answers each script
 * (stdout, or null for a failure); `bd` answers each `bd` argv; `rootOf`
 * says where the session is at each ask, a folder under `/work/` being a
 * repository of its own and any other none. `pane` starts open or not, and
 * gathers the background of each open.
 */
function world(
  on: On,
  sqlite: (sql: string) => string | null,
  bd: (argv: readonly string[]) => string = () => '',
  rootOf: () => string = () => ROOT,
  pane: PaneSurface = { isUp: false, painted: [] },
): Calls {
  const calls: Calls = { sql: [], bd: [] }
  on('session.start', (_$, e) => ({ cwd: e.cwd }))
  on('session.attach', (_$, e) => ({ clientId: e.clientId }))
  on('ui.log', () => ({ value: undefined }))
  on('session.id', () => ({ value: 's1' }))
  on('session.repo', () => {
    const root = rootOf()
    return { value: root.startsWith('/work/') ? { root, remote: null, internal: false, name: null } : null }
  })
  on('session.root', () => ({ value: rootOf() }))
  on('ui.panes', () => ({
    value: pane.isUp ? [{ id: 'ledger', title: 'Ledger', isShown: true, isFocused: false, isPlaced: true }] : [],
  }))
  on('ui.open', (_$, e) => {
    pane.isUp = true
    pane.painted.push(e.backgroundColor)
    return { value: { isPlaced: true } }
  })
  // The ring moves wherever it is asked; a test's pane holds no keyboard
  // for the engine to refuse it by.
  on('ui.focus', () => ({}))
  on('env.get', () => ({ value: '/home/pat' }))
  on('command.register', () => ({ value: { command: 'ledger' } }))
  on('tool.register', () => ({ value: { tool: TOOL } }))
  on('process.run', (_$, e) => {
    const ok = (stdout: string) => ({
      value: { exitCode: 0, stdout, stderr: '', isStdoutTruncated: false, isStderrTruncated: false },
    })
    if (e.argv[0] === 'sqlite3') {
      const sql = e.init?.stdin ?? ''
      calls.sql.push(sql)
      // Every session links to a ledger session at start; a stand-in that
      // holds nothing for the link answers with this one.
      const answer = sql.includes('SELECT ledger_session FROM session_links') ? (sqlite(sql) || LINKED) : sqlite(sql)
      return answer === null
        ? { value: { exitCode: 1, stdout: '', stderr: 'Error: disk I/O error', isStdoutTruncated: false, isStderrTruncated: false } }
        : ok(answer)
    }
    if (e.argv[0] === 'bd') {
      calls.bd.push({ argv: e.argv, cwd: e.init?.cwd })
      return ok(bd(e.argv))
    }
    return ok('')
  })

  return calls
}

/** The ledger session every test session is linked to. */
const LINKED = '[{"ledger_session":"S-0001"}]'

/** A database that accepts every script and holds nothing. */
const empty = (): string => ''

/** The row `load` reads for the test session's ledger session, in no topic and not yet asked. */
const UNASKED =
  '[{"project":"/work/repo","id":"S-0001","topic":null,"name":"Oct 25","name_source":"date",' +
  '"topic_asked_at":null,"created_at":"2026-10-25T12:00:00.000Z","updated_at":"2026-10-25T12:00:00.000Z"}]'

/** A database holding only the test session's unasked ledger session. */
const unasked = (sql: string): string => (sql.includes('FROM sessions\nORDER BY') ? UNASKED : '')

const start = ($: Engine) => $.session.start({ cwd: ROOT, surface: 'terminal', isInteractive: true })

/**
 * Opens the pane as the person does, with /ledger, which links the session
 * on its first use, then mounts it to be read and pressed.
 */
const openPane = async ($: Engine) => {
  await $.command.run({
    command: 'ledger',
    args: '',
    origin: { kind: 'composer' },
    presentation: { isFullscreen: false, columns: 80 },
  } as Parameters<Engine['command']['run']>[0])
  return $.ui.mount(PANE)
}

/**
 * Calls the plugin's own tool. The generated tool types list a plugin's
 * registered tool only once that plugin has loaded, so the input is cast.
 */
const callLedger = ($: Engine, input: Readonly<Record<string, unknown>>) =>
  $.tool.call({ tool: TOOL, ...input } as unknown as Parameters<Engine['tool']['call']>[0])

/** Calls the plugin's reading tool, its input cast for the same reason. */
const callQuery = ($: Engine, input: Readonly<Record<string, unknown>>) =>
  $.tool.call({ tool: QUERY_TOOL, ...input } as unknown as Parameters<Engine['tool']['call']>[0])

describe('a broken database', () => {
  // The ledger is an aid; when it cannot write, the session's own work must
  // go on exactly as without it, and the person must be able to see why.
  test('never touches a tool call, refuses its own tools, and says why in the pane', async ($, on) => {
    world(on, () => null)
    on('tool.call', { tool: 'Bash' }, () => ({ result: { stdout: '✓ Created issue: probe-1z1 — x', stderr: '', interrupted: false } }))
    await start($)

    const ran = await $.tool.call({ tool: 'Bash', command: 'bd create --title=x --description=y' })
    expect(ran.deny).toBeUndefined()
    expect((ran.result as { stdout: string }).stdout).toBe('✓ Created issue: probe-1z1 — x')

    const refused = await callLedger($, { action: 'open', title: 'x' })
    expect(refused.deny).toMatch(/unavailable/)
    const unread = await callQuery($, {})
    expect(unread.deny).toMatch(/unavailable/)

    const ui = await $.ui.mount(PANE)
    expect((await ui.find({ type: 'Text', text: /Ledger error/ }))?.text).toMatch(/disk I\/O error/)
    await ui.unmount()
  })
})

describe('a failing write', () => {
  // The database can open and still fail mid-session (a full disk, a lock
  // held past the timeout); a capture that fails must still hand the tool's
  // result back untouched.
  test('leaves the tool call’s result as it was', async ($, on) => {
    world(
      on,
      sql => (sql.includes('INSERT INTO items') && sql.includes('probe-1z1') ? null : ''),
      argv => (argv[1] === 'config' ? 'probe\n' : '[{"id":"probe-1z1","title":"x","status":"open"}]'),
    )
    on('tool.call', { tool: 'Bash' }, () => ({ result: { stdout: '✓ Created issue: probe-1z1 — x', stderr: '', interrupted: false } }))
    await start($)

    const ran = await $.tool.call({ tool: 'Bash', command: 'bd create --title=x --description=y' })
    expect(ran.deny).toBeUndefined()
    expect((ran.result as { stdout: string }).stdout).toBe('✓ Created issue: probe-1z1 — x')

    const ui = await $.ui.mount(PANE)
    expect((await ui.find({ type: 'Text', text: /Ledger error/ }))?.text).toMatch(/recording beads/)
    await ui.unmount()
  })
})

describe('capture', () => {
  // A bead created in the shell is tracked under the ID bd printed, with
  // the title bd list gives, asked in the project's own folder.
  test('a bd create is tracked from its output', async ($, on) => {
    const calls = world(on, empty, argv =>
      argv[1] === 'config' ? 'probe\n' : '[{"id":"probe-1z1","title":"First probe","status":"open"}]',
    )
    on('tool.call', { tool: 'Bash' }, () => ({
      result: { stdout: '✓ Created issue: probe-1z1 — First probe\n', stderr: '', interrupted: false },
    }))
    await start($)

    await $.tool.call({ tool: 'Bash', command: 'bd create --title="First probe" --description=x' })
    expect(calls.bd.at(-1)).toEqual({
      argv: ['bd', 'list', '--json', '--all', '--include-ephemeral', '--limit', '0', '--id', 'probe-1z1'],
      cwd: ROOT,
    })
    const tracked = calls.sql.find(sql => sql.includes("'bead'") && sql.includes('probe-1z1'))
    expect(tracked).toMatch(/First probe/)
  })

  // When bd does not answer, every bead status shown may be stale: the pane
  // says so rather than skipping the refresh unseen, and the next answer
  // takes the warning away.
  test('a refresh bd does not answer is shown until one succeeds', async ($, on) => {
    let isAnswering = false
    world(on, empty, argv => {
      if (argv[1] === 'config') return 'probe\n'
      return isAnswering ? '[{"id":"probe-1z1","title":"First probe","status":"open"}]' : 'Error: timed out'
    })
    on('tool.call', { tool: 'Bash' }, () => ({
      result: { stdout: '✓ Created issue: probe-1z1 — First probe\n', stderr: '', interrupted: false },
    }))
    await start($)

    await $.tool.call({ tool: 'Bash', command: 'bd create --title="First probe" --description=x' })
    const ui = await $.ui.mount(PANE)
    expect((await ui.find({ type: 'Text', text: /did not answer/ }))?.text).toMatch(/bd did not answer .*may be stale/)

    isAnswering = true
    await $.tool.call({ tool: 'Bash', command: 'bd create --title="First probe" --description=x' })
    expect(await ui.find({ type: 'Text', text: /did not answer/ })).toBeUndefined()
    await ui.unmount()
  })

  // A command that runs no changing bd subcommand costs nothing.
  test('other shell commands are not looked at', async ($, on) => {
    const calls = world(on, empty)
    on('tool.call', { tool: 'Bash' }, () => ({ result: { stdout: 'probe-1z1', stderr: '', interrupted: false } }))
    await start($)
    const before = calls.sql.length

    await $.tool.call({ tool: 'Bash', command: 'bd show probe-1z1' })
    expect(calls.sql.length).toBe(before)
    expect(calls.bd).toEqual([])
  })

  // A question answered in the dialog is a settled decision; the answer is
  // what the person picked.
  test('an answered dialog question is recorded resolved', async ($, on) => {
    const calls = world(on, empty)
    on('tool.call', { tool: 'AskUserQuestion' }, () => ({
      result: { questions: [], answers: { 'Which store?': 'SQLite' } },
    }))
    await start($)

    await $.tool.call({
      tool: 'AskUserQuestion',
      questions: [{ question: 'Which store?', header: 'Store', multiSelect: false, options: [{ label: 'SQLite', description: '' }, { label: 'JSON', description: '' }] }],
    })
    const recorded = calls.sql.find(sql => sql.includes('Which store?'))
    expect(recorded).toMatch(/"status":"resolved"/)
    expect(recorded).toMatch(/"resolution":"SQLite"/)
    expect(recorded).toMatch(/"ledgerSession":"S-0001"/)
  })

  // The topic question's answer is the person's choice of topic: the
  // plugin makes the topic and files the session under it, and the
  // question itself is never recorded as a decision.
  test('an answered topic question files the session, and is not a decision', async ($, on) => {
    const calls = world(on, sql => (sql.includes('SELECT id FROM topics') ? '[{"id":"T-0001"}]' : ''))
    on('tool.call', { tool: 'AskUserQuestion' }, () => ({
      result: { questions: [], answers: { 'Which ledger topic should this session belong to?': 'Parser' } },
    }))
    await start($)

    await $.tool.call({
      tool: 'AskUserQuestion',
      questions: [
        {
          question: 'Which ledger topic should this session belong to?',
          header: 'Topic',
          multiSelect: false,
          options: [{ label: 'No topic for now', description: '' }, { label: "I'll choose in /ledger", description: '' }],
        },
      ],
    })
    expect(calls.sql.some(sql => sql.includes('topic_asked_at = COALESCE'))).toBe(true)
    expect(calls.sql.find(sql => sql.includes('INSERT INTO topics'))).toMatch(/"name":"Parser"/)
    expect(calls.sql.find(sql => sql.includes('UPDATE sessions SET topic = '))).toMatch(/"topic":"T-0001"/)
    expect(calls.sql.some(sql => sql.includes("'decision'") && sql.includes('Which ledger topic'))).toBe(false)
  })

  // A dialog the idle timeout resolved was answered by no one: the session
  // stays unsorted, whatever the timeout picked.
  test('an idle-resolved topic question files nothing', async ($, on) => {
    const calls = world(on, empty)
    on('tool.call', { tool: 'AskUserQuestion' }, () => ({
      result: { questions: [], answers: { 'Which ledger topic should this session belong to?': 'Parser' }, afkTimeoutMs: 60000 },
    }))
    await start($)

    await $.tool.call({
      tool: 'AskUserQuestion',
      questions: [{ question: 'Which ledger topic should this session belong to?', header: 'Topic', multiSelect: false, options: [] }],
    })
    expect(calls.sql.some(sql => sql.includes('INSERT INTO topics'))).toBe(false)
  })
})

describe('the tool', () => {
  // open must hand back the ID Claude resolves with later; resolving an ID
  // the project does not have must be refused, not silently accepted.
  test('open returns an ID; an unknown ID is refused', async ($, on) => {
    world(on, empty)
    await start($)

    const opened = await callLedger($, { action: 'open', title: 'Which store?', options: ['SQLite', 'JSON'] })
    expect(String(opened.result)).toMatch(/^Opened D-[0-9A-Z]{4}\./)
    const unknown = await callLedger($, { action: 'resolve', id: 'D-ZZZZ', resolution: 'x' })
    expect(unknown.deny).toBe('No decision D-ZZZZ in this project.')
    const malformed = await callLedger($, { action: 'open' })
    expect(malformed.deny).toBe('open needs a title.')
  })
  /** The ledger answering an edit with `outcome`, as its closing SELECT prints it. */
  const editing = (outcome: string) => (sql: string): string =>
    sql.includes("'agent', 'edited'") ? `[{"outcome":"${outcome}"}]` : ''

  // An edit keeps the decision's ID, so Claude goes on resolving the same
  // one; the new wording must reach the store as given.
  test('edit changes an open decision and keeps its id', async ($, on) => {
    const calls = world(on, editing('edited'))
    await start($)

    const edited = await callLedger($, { action: 'edit', id: 'D-AAAA', title: 'Which store, now?', options: ['SQLite'] })
    expect(edited.result).toBe('Edited D-AAAA; it keeps its id.')
    const script = calls.sql.find(sql => sql.includes("'agent', 'edited'"))
    expect(script).toContain('"title":"Which store, now?"')
    expect(script).toContain('"options":"[\\"SQLite\\"]"')
  })

  // Each way an edit can fail says why, so Claude neither believes it
  // edited nor retries something that cannot succeed.
  test('edit is refused, saying why, when it cannot be made', async ($, on) => {
    let outcome = 'missing'
    world(on, sql => editing(outcome)(sql))
    await start($)

    expect((await callLedger($, { action: 'edit', id: 'D-ZZZZ', title: 'x' })).deny).toBe('No decision D-ZZZZ in this project.')
    outcome = 'settled'
    expect((await callLedger($, { action: 'edit', id: 'D-AAAA', title: 'x' })).deny).toBe(
      'D-AAAA is settled; only an open decision can be edited.',
    )
    outcome = 'unchanged'
    expect((await callLedger($, { action: 'edit', id: 'D-AAAA', title: 'x' })).deny).toBe('That edit leaves D-AAAA as it is.')
    expect((await callLedger($, { action: 'edit', id: 'D-AAAA' })).deny).toBe('edit needs a new title, new options, or both.')
  })
})

describe('the reading tool', () => {
  /** The rows `load` reads for one bead the session tracks, whose cached status is open. */
  const TRACKED =
    '[{"project":"/work/repo","id":"ws-a","ledger_session":"S-0001","kind":"bead","title":"First bead","status":"open",' +
    '"options":"[]","resolution":null,"source":"shell","promoted_to":null,"session_id":"s1",' +
    '"created_at":"2026-10-25T12:00:00.000Z","updated_at":"2026-10-25T12:00:00.000Z","settled_at":null}]'
  const isItemsLoad = (sql: string): boolean => sql.includes('FROM items\nORDER BY')
  /** A database holding the test session and that bead. */
  const tracking = (sql: string): string => {
    if (isItemsLoad(sql)) return TRACKED
    return sql.includes('SELECT id FROM items') ? '[{"id":"ws-a"}]' : unasked(sql)
  }

  // Claude acts on the status it is told, so bd is asked first and what it
  // says is written before the ledger is read for the answer.
  test('beads are refreshed before the ledger is read', async ($, on) => {
    const calls = world(on, tracking, () => '[{"id":"ws-a","title":"First bead","status":"blocked"}]')
    await start($)

    const answer = await callQuery($, {})
    expect(answer.result).toBe('This session (in no topic): 1 open\nws-a  bead  open  First bead')
    expect(calls.bd.map(call => call.argv[1])).toEqual(['list'])
    const refreshed = calls.sql.findIndex(sql => sql.includes('"status":"blocked"'))
    expect(refreshed).toBeGreaterThan(-1)
    expect(calls.sql.map(isItemsLoad).lastIndexOf(true)).toBeGreaterThan(refreshed)
  })

  // What the ledger holds is worth having when bd is away, so long as it
  // does not pass for fresh.
  test('a bd that does not answer leaves the cache, with a warning', async ($, on) => {
    world(on, tracking, () => 'Error: timed out')
    await start($)

    const lines = String((await callQuery($, {})).result).split('\n')
    expect(lines[1]).toBe('ws-a  bead  open  First bead')
    expect(lines.at(-1)).toBe('Warning: bead statuses may be stale: bd list exited 0 without a list')
  })

  // bd takes seconds to answer; a query it has no part in does not wait,
  // nor does one that is refused, whether malformed or naming no topic.
  test('bd is asked only for a list that may hold beads', async ($, on) => {
    const calls = world(on, tracking)
    await start($)

    expect((await callQuery($, { kind: 'decision' })).result).toBe('This session (in no topic) (decisions only): 0 open')
    expect((await callQuery($, { topic: 'Nope' })).deny).toBe('No topic "Nope" in this project. It has no active topics.')
    expect((await callQuery($, { id: 'ws-a' })).deny).toBe('ws-a is a bead; run bd show ws-a.')
    expect((await callQuery($, { kind: 'epic' })).deny).toBe('kind must be one of bead, decision, all.')
    expect(calls.bd).toEqual([])
  })

  // The state still holds the ledger as last read; answering from it would
  // pass old items off as the present ones.
  test('a ledger that cannot be read is refused, not answered from memory', async ($, on) => {
    let isFailing = false
    world(on, sql => (isFailing && isItemsLoad(sql) ? null : tracking(sql)))
    await start($)

    isFailing = true
    const refused = await callQuery($, { kind: 'decision' })
    expect(refused.result).toBeUndefined()
    expect(refused.deny).toMatch(/^The ledger could not be read: .*disk I\/O error/)
  })

  // The beads' own bookkeeping failing in the database is not bd's doing,
  // but leaves their statuses as stale.
  test('a refresh the database refuses is warned of too', async ($, on) => {
    world(
      on,
      sql => (sql.includes('"status":"blocked"') ? null : tracking(sql)),
      () => '[{"id":"ws-a","title":"First bead","status":"blocked"}]',
    )
    await start($)

    expect(String((await callQuery($, {})).result)).toMatch(/\nWarning: bead statuses may be stale: .*disk I\/O error/)
  })
})

describe('the tool across projects', () => {
  /** One ledger session row of `project`, as `load` reads it. */
  const sessionRow = (project: string, id: string): string =>
    `{"project":"${project}","id":"${id}","topic":null,"name":"Dec 5","name_source":"date",` +
    '"topic_asked_at":"2026-12-05T12:00:00.000Z","created_at":"2026-12-05T12:00:00.000Z","updated_at":"2026-12-05T12:00:00.000Z"}'
  /** A ledger holding sessions in this project, in `/work/other`, and in `/elsewhere/twin` and `/work/twin`. */
  const projects = (sql: string): string =>
    sql.includes('FROM sessions\nORDER BY')
      ? `[${[
          sessionRow(ROOT, 'S-0001'),
          sessionRow('/work/other', 'S-0002'),
          sessionRow('/work/twin', 'S-0003'),
          sessionRow('/elsewhere/twin', 'S-0004'),
        ].join(',')}]`
      : sql.includes('UPDATE items SET')
        ? '[{"id":"D-AAAA"}]'
        : ''

  // A decision answered from another project's tier is settled there: the
  // update must name that project's root, not the session's own.
  test('resolve with a project name settles the decision in that project', async ($, on) => {
    const calls = world(on, projects)
    await start($)

    const resolved = await callLedger($, { action: 'resolve', id: 'D-AAAA', resolution: 'b', project: 'other' })
    expect(resolved.result).toBe('Resolved D-AAAA.')
    const update = calls.sql.find(sql => sql.includes('UPDATE items SET'))
    expect(update).toContain('"project":"/work/other"')
  })

  // Settling in the wrong one of two same-named projects would close the
  // wrong decision, so a shared name is refused and nothing is written.
  test('a name two projects share is refused, and nothing is settled', async ($, on) => {
    const calls = world(on, projects)
    await start($)

    const dropped = await callLedger($, { action: 'drop', id: 'D-AAAA', project: 'twin' })
    expect(dropped.deny).toBe('More than one project is named twin: /work/twin, /elsewhere/twin. Give its root instead.')
    expect(calls.sql.some(sql => sql.includes('UPDATE items SET'))).toBe(false)
  })

  // The refusal must say which project was searched, since it is not the
  // session's own.
  test('an unknown ID in a named project is refused naming that project', async ($, on) => {
    world(on, sql => (sql.includes('UPDATE items SET') ? '' : projects(sql)))
    await start($)

    const unknown = await callLedger($, { action: 'resolve', id: 'D-ZZZZ', resolution: 'x', project: '/work/other' })
    expect(unknown.deny).toBe('No decision D-ZZZZ in other.')
  })
})

describe('telling Claude', () => {
  // What the person changed in the pane reaches Claude with their next
  // prompt, so it does not act on a list that has moved on.
  test('the person’s changes ride along with the next prompt', async ($, on) => {
    world(on, sql =>
      sql.includes('SELECT item_id') ? '[{"item_id":"D-AAAA","title":"Which store?","action":"resolved","detail":"SQLite"}]' : '',
    )
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)

    const entered = await $.prompt.submit({ text: 'carry on', wait: false, origin: { kind: 'composer' } })
    expect('drop' in entered ? [] : entered.context).toEqual([
      'Since your last turn, the person changed the decision ledger:\n- resolved D-AAAA (Which store?): SQLite',
    ])
  })

  // An interactive session not yet in a topic is asked once, on its first
  // prompt, which also names its ledger session.
  test('the first prompt carries the topic question and is kept whole', async ($, on) => {
    const calls = world(on, unasked)
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)

    const entered = await $.prompt.submit({ text: 'Update the parser', wait: false, origin: { kind: 'composer' } })
    const context = 'drop' in entered ? [] : (entered.context ?? [])
    expect(context.some(text => text.includes('Which ledger topic should this session belong to?'))).toBe(true)
    expect(calls.sql.find(sql => sql.includes('SET first_prompt'))).toMatch(/"prompt":"Update the parser"/)
    expect(calls.sql.some(sql => sql.includes("name_source = 'prompt'"))).toBe(false)
    expect(calls.sql.some(sql => sql.includes('topic_asked_at = COALESCE'))).toBe(true)
  })
})

/** Whether any script registered `root` as a project. */
const registered = (calls: Calls, root: string): boolean =>
  calls.sql.some(sql => sql.includes('INSERT INTO projects') && sql.includes(`"root":"${root}"`))

describe('where a session is', () => {
  // A desktop spare starts in a folder of its own, with no one at it and
  // nothing attached, and may never be used: starting must leave nothing in
  // the ledger. Taken up, it keeps its ID and a client attaches, by when its
  // root is the project; the first prompt then files it there and puts the
  // topic question, as the person is now at it.
  test('a spare taken up is filed in the project it was opened in, and asked', async ($, on) => {
    let root = '/home/pat/.claude/spares/spare-7Q5HYK'
    const calls = world(on, unasked, () => '', () => root)
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await $.session.start({ cwd: root, surface: null, isInteractive: false })
    expect(calls.sql.some(sql => /INSERT INTO (projects|sessions|session_links)/.test(sql))).toBe(false)

    root = ROOT
    await $.session.attach({ surface: 'desktop', clientId: 'desktop-2' })
    const entered = await $.prompt.submit({ text: 'Review the open beads', wait: false, origin: { kind: 'composer' } })
    const context = 'drop' in entered ? [] : (entered.context ?? [])
    expect(registered(calls, ROOT)).toBe(true)
    expect(calls.sql.some(sql => sql.includes('spares'))).toBe(false)
    expect(context.some(text => text.includes('Which ledger topic should this session belong to?'))).toBe(true)
  })

  // A `/cd` moves the session's root: what it records from then on is the
  // new project's, under a ledger session of its own there.
  test('a session whose root moves is linked again in the new project', async ($, on) => {
    let root = ROOT
    const calls = world(on, unasked, () => '', () => root)
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)
    await $.prompt.submit({ text: 'First', wait: false, origin: { kind: 'composer' } })
    expect(registered(calls, ROOT)).toBe(true)

    root = '/work/other'
    await $.prompt.submit({ text: 'Second', wait: false, origin: { kind: 'composer' } })
    expect(registered(calls, '/work/other')).toBe(true)
    expect(calls.sql.some(sql => sql.includes('session_links') && sql.includes('"project":"/work/other"'))).toBe(true)
  })

  // A run with no one at it (`-p`, the SDK) never attaches: it records what
  // it does, and is never asked which topic it belongs to.
  test('a run no one attaches to captures, and is not asked', async ($, on) => {
    const calls = world(on, unasked, argv =>
      argv[1] === 'config' ? 'probe\n' : '[{"id":"probe-1z1","title":"First probe","status":"open"}]',
    )
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    on('tool.call', { tool: 'Bash' }, () => ({
      result: { stdout: '✓ Created issue: probe-1z1 — First probe\n', stderr: '', interrupted: false },
    }))
    await $.session.start({ cwd: ROOT, surface: null, isInteractive: false })

    const entered = await $.prompt.submit({ text: 'Make a bead', wait: false, origin: { kind: 'composer' } })
    const context = 'drop' in entered ? [] : (entered.context ?? [])
    expect(context.some(text => text.includes('Which ledger topic'))).toBe(false)
    await $.tool.call({ tool: 'Bash', command: 'bd create --title="First probe" --description=x' })
    expect(calls.sql.some(sql => sql.includes("'bead'") && sql.includes('probe-1z1'))).toBe(true)
  })
})

describe('the pane', () => {
  // The pane opens on the session's own topic, here Unsorted, and pressing
  // a tier row twice drills into it: the first press selects, the second
  // acts.
  test('opens at the session’s tier and drills on a second press', async ($, on) => {
    world(on, unasked)
    await start($)

    const ui = await openPane($)
    expect((await ui.find({ key: 'breadcrumb' }))?.text).toBe('Ledger · All › repo › Unsorted')
    const row = JSON.stringify({ row: 'session', project: ROOT, session: 'S-0001' })
    expect((await ui.find({ key: row }))?.text).toMatch(/S-0001 Oct 25 ◂ this session/)
    await ui.press({ key: row })
    await ui.press({ key: row })
    expect((await ui.find({ key: 'breadcrumb' }))?.text).toBe('Ledger · All › repo › Unsorted › S-0001 Oct 25')
    await ui.press({ key: 'up' })
    await ui.press({ key: 'up' })
    expect((await ui.find({ key: 'breadcrumb' }))?.text).toBe('Ledger · All › repo')
    await ui.unmount()
  })

  // A crumb above the tier shown goes straight to its tier in one press,
  // without stepping up through the tiers between; the tier shown is not
  // a button, since pressing it would go nowhere.
  test('a crumb goes straight to its tier', async ($, on) => {
    world(on, unasked)
    await start($)

    const ui = await openPane($)
    const row = JSON.stringify({ row: 'session', project: ROOT, session: 'S-0001' })
    await ui.press({ key: row })
    await ui.press({ key: row })
    expect((await ui.find({ key: 'breadcrumb' }))?.text).toBe('Ledger · All › repo › Unsorted › S-0001 Oct 25')
    expect(await ui.find({ type: 'Button', key: 'crumb-topic' })).toBeDefined()
    expect(await ui.find({ type: 'Button', key: 'crumb-session' })).toBeUndefined()
    await ui.press({ key: 'crumb-all' })
    expect((await ui.find({ key: 'breadcrumb' }))?.text).toBe('Ledger · All')
    expect(await ui.find({ type: 'Button', key: 'crumb-all' })).toBeUndefined()
    await ui.unmount()
  })

  // A bead's row expands to bd's own text, asked when expanded; pressing
  // it again folds it away.
  test('a bead’s detail expands from bd show and collapses', async ($, on) => {
    const bead =
      '[{"project":"/work/repo","id":"probe-1z1","ledger_session":"S-0001","kind":"bead","title":"First probe",' +
      '"status":"open","options":"[]","resolution":null,"source":"shell","promoted_to":null,"session_id":"s1",' +
      '"created_at":"2026-10-25T12:00:00.000Z","updated_at":"2026-10-25T12:00:00.000Z","settled_at":null}]'
    const calls = world(
      on,
      sql => (sql.includes('FROM items\nORDER BY') ? bead : unasked(sql)),
      argv => (argv[1] === 'show' && argv[2] === 'probe-1z1' ? 'probe-1z1 · First probe   [P2 · OPEN]   \n\nDESCRIPTION\n' : '[]'),
    )
    await start($)

    const ui = await openPane($)
    const row = JSON.stringify({ row: 'item', project: ROOT, id: 'probe-1z1' })
    await ui.press({ key: row })
    await ui.press({ key: row })
    expect(calls.bd.at(-1)).toEqual({ argv: ['bd', 'show', 'probe-1z1'], cwd: ROOT })
    expect((await ui.find({ type: 'Text', text: /DESCRIPTION/ }))?.text).toBe('      DESCRIPTION')
    await ui.press({ key: row })
    expect(await ui.find({ type: 'Text', text: /DESCRIPTION/ })).toBeUndefined()
    await ui.unmount()
  })

  // Filing a session is the person's act: t on a session row opens a
  // picker of the project's active topics, and picking one files the
  // session there and waits as a note for Claude. An Unsorted session is
  // not offered Unsorted.
  test('t adds a selected Unsorted session to a picked topic', async ($, on) => {
    const topics =
      '[{"project":"/work/repo","id":"T-0001","name":"Parser","archived_at":null,' +
      '"created_at":"2026-10-25T12:00:00.000Z","updated_at":"2026-10-25T12:00:00.000Z"}]'
    const calls = world(on, sql => (sql.includes('FROM topics\nORDER BY') ? topics : unasked(sql)))
    await start($)

    const ui = await openPane($)
    expect(await ui.find({ key: 'add to topic' })).toBeUndefined()
    await ui.press({ key: JSON.stringify({ row: 'session', project: ROOT, session: 'S-0001' }) })
    await ui.press({ key: 'add to topic' })
    expect(await ui.find({ type: 'Text', text: 'Add S-0001 to a topic:' })).toBeDefined()
    expect(await ui.find({ key: 'pick-unsorted' })).toBeUndefined()
    await ui.press({ key: 'pick-T-0001' })
    const attached = calls.sql.find(sql => sql.includes('UPDATE sessions SET topic = '))
    expect(attached).toMatch(/"session":"S-0001"/)
    expect(attached).toMatch(/"topic":"T-0001"/)
    expect(attached).toMatch(/'attached'/)
    await ui.unmount()
  })

  // A session already in a topic is moved: the picker leaves out the
  // topic it is in and offers Unsorted.
  test('t moves a session in a topic to another, or to Unsorted', async ($, on) => {
    const topics =
      '[{"project":"/work/repo","id":"T-0001","name":"Parser","archived_at":null,' +
      '"created_at":"2026-10-25T12:00:00.000Z","updated_at":"2026-10-25T12:00:00.000Z"},' +
      '{"project":"/work/repo","id":"T-0002","name":"Lexer","archived_at":null,' +
      '"created_at":"2026-10-25T12:00:00.000Z","updated_at":"2026-10-25T12:00:00.000Z"}]'
    const filed = UNASKED.replace('"topic":null', '"topic":"T-0001"').replace('"topic_asked_at":null', '"topic_asked_at":"2026-10-25T12:00:00.000Z"')
    world(on, sql => (sql.includes('FROM topics\nORDER BY') ? topics : sql.includes('FROM sessions\nORDER BY') ? filed : ''))
    await start($)

    const ui = await openPane($)
    await ui.press({ key: JSON.stringify({ row: 'session', project: ROOT, session: 'S-0001' }) })
    await ui.press({ key: 'move to topic' })
    expect(await ui.find({ type: 'Text', text: 'Move S-0001 to:' })).toBeDefined()
    expect(await ui.find({ key: 'pick-T-0001' })).toBeUndefined()
    expect(await ui.find({ key: 'pick-T-0002' })).toBeDefined()
    expect(await ui.find({ key: 'pick-unsorted' })).toBeDefined()
    await ui.unmount()
  })

  // A label alone does not say what a key does: each key's line waits
  // hidden for a hover, and h lists every key shown with its line,
  // following the tier; h again hides the list.
  test('h lists what each shown key does', async ($, on) => {
    world(on, unasked)
    await start($)

    const ui = await openPane($)
    expect((await ui.find({ key: 'about-u' }))?.props).toMatchObject({ display: 'none' })
    expect(await ui.find({ key: 'help-u' })).toBeUndefined()
    await ui.press({ key: 'help' })
    expect(await ui.find({ key: 'help-s' })).toBeDefined()
    expect((await ui.find({ key: 'help-u' }))?.text).toBe('u up: goes up one tier')
    expect(await ui.find({ key: 'help-n' })).toBeUndefined()
    await ui.press({ key: 'up' })
    expect((await ui.find({ key: 'help-n' }))?.text).toMatch(/^n new topic: makes a topic in this project/)
    await ui.press({ key: 'hide help' })
    expect(await ui.find({ key: 'help-u' })).toBeUndefined()
    await ui.unmount()
  })

  // The keys follow the tier: topics are made in a project, and sessions
  // are filed where they are listed or shown.
  test('n shows only in a project, t only on a session', async ($, on) => {
    world(on, unasked)
    await start($)

    const ui = await openPane($)
    expect(await ui.find({ key: 'new topic' })).toBeUndefined()
    await ui.press({ key: 'up' })
    expect(await ui.find({ key: 'new topic' })).toBeDefined()
    expect(await ui.find({ key: 'add to topic' })).toBeUndefined()
    await ui.press({ key: 'up' })
    expect(await ui.find({ key: 'new topic' })).toBeUndefined()
    await ui.unmount()
  })

  // Continuing an earlier session moves this session's writing there, so
  // later captures land in it.
  test('c makes this session continue an earlier one', async ($, on) => {
    const earlier =
      '[{"project":"/work/repo","id":"S-0002","topic":null,"name":"Oct 22","name_source":"prompt",' +
      '"topic_asked_at":"2026-10-22T12:00:00.000Z","created_at":"2026-10-22T12:00:00.000Z","updated_at":"2026-10-22T12:00:00.000Z"}]'
    const item =
      '[{"project":"/work/repo","id":"D-AAAA","ledger_session":"S-0002","kind":"decision","title":"Old",' +
      '"status":"open","options":"[]","resolution":null,"source":"tool","promoted_to":null,"session_id":"old",' +
      '"created_at":"2026-10-22T12:00:00.000Z","updated_at":"2026-10-22T12:00:00.000Z","settled_at":null}]'
    const calls = world(on, sql =>
      sql.includes('FROM sessions\nORDER BY')
        ? JSON.stringify([...JSON.parse(UNASKED), ...JSON.parse(earlier)])
        : sql.includes('FROM items\nORDER BY')
          ? item
          : '',
    )
    await start($)

    const ui = await openPane($)
    const row = JSON.stringify({ row: 'session', project: ROOT, session: 'S-0002' })
    await ui.press({ key: row })
    await ui.press({ key: 'continue here' })
    const moved = calls.sql.find(sql => sql.includes('UPDATE session_links SET ledger_session'))
    expect(moved).toMatch(/"from":"S-0001"/)
    expect(moved).toMatch(/"to":"S-0002"/)
    expect((await ui.find({ key: row }))?.text).toMatch(/◂ this session/)
    await ui.unmount()
  })

  // A session's opening prompt is shown collapsed to its start, and opened in
  // full: nothing of it is cut away for good, and a long one does not fill
  // the pane until asked for.
  test('a session shows its opening prompt, collapsed until expanded', async ($, on) => {
    const prompt = `I want to add the ability to clear a bead from the ledger.\n\nAnd ${'more '.repeat(40)}Zebra`
    const withPrompt = JSON.stringify(
      JSON.parse(UNASKED).map((row: Record<string, unknown>) => ({ ...row, first_prompt: prompt })),
    )
    world(on, sql => (sql.includes('FROM sessions\nORDER BY') ? withPrompt : ''))
    await start($)
    const ui = await openPane($)
    const row = JSON.stringify({ row: 'session', project: ROOT, session: 'S-0001' })
    await ui.press({ key: row })
    await ui.press({ key: row })

    expect((await ui.find({ key: 'opened-with' }))?.text).toMatch(/^▸ Opened with: I want to add the ability/)
    expect(await ui.find({ type: 'Text', text: /Zebra/ })).toBeUndefined()
    await ui.press({ key: 'opened-with' })
    expect((await ui.find({ key: 'opened-with' }))?.text).toBe('▾ Opened with:')
    expect(await ui.find({ type: 'Text', text: /Zebra/ })).toBeDefined()
    await ui.press({ key: 'opened-with' })
    expect(await ui.find({ type: 'Text', text: /Zebra/ })).toBeUndefined()
    await ui.unmount()
  })

  // Moving is cut and paste: m holds an item, the hold outlasts navigation,
  // and m on a session, or on a topic or Unsorted, puts the item there.
  describe('moving an item', () => {
    const earlier =
      '[{"project":"/work/repo","id":"S-0002","topic":null,"name":"Oct 22","name_source":"prompt",' +
      '"topic_asked_at":"2026-10-22T12:00:00.000Z","created_at":"2026-10-22T12:00:00.000Z","updated_at":"2026-10-22T12:00:00.000Z"}]'
    const item =
      '[{"project":"/work/repo","id":"D-AAAA","ledger_session":"S-0002","kind":"decision","title":"Old",' +
      '"status":"open","options":"[]","resolution":null,"source":"tool","promoted_to":null,"session_id":"old",' +
      '"created_at":"2026-10-22T12:00:00.000Z","updated_at":"2026-10-22T12:00:00.000Z","settled_at":null}]'
    const topics =
      '[{"project":"/work/repo","id":"T-0001","name":"Parser","archived_at":null,' +
      '"created_at":"2026-10-25T12:00:00.000Z","updated_at":"2026-10-25T12:00:00.000Z"}]'
    const ledger = (sql: string): string =>
      sql.includes('FROM sessions\nORDER BY')
        ? JSON.stringify([...JSON.parse(UNASKED), ...JSON.parse(earlier)])
        : sql.includes('FROM items\nORDER BY')
          ? item
          : sql.includes('FROM topics\nORDER BY')
            ? topics
            : ''
    const itemRow = JSON.stringify({ row: 'item', project: ROOT, id: 'D-AAAA' })
    const held = { type: 'Text', text: /^Moving D-AAAA/ } as const

    test('into another session', async ($, on) => {
      const calls = world(on, ledger)
      await start($)
      const ui = await openPane($)
      await ui.press({ key: itemRow })
      await ui.press({ key: 'move' })
      expect(await ui.find(held)).toBeDefined()

      const sessionRow = JSON.stringify({ row: 'session', project: ROOT, session: 'S-0001' })
      await ui.press({ key: sessionRow })
      expect((await ui.find({ key: 'move-here' }))?.text).toMatch(/move here/)
      await ui.press({ key: 'move-here' })
      const moved = calls.sql.find(sql => sql.includes('UPDATE items SET ledger_session'))
      expect(moved).toMatch(/"id":"D-AAAA"/)
      expect(moved).toMatch(/"target":"S-0001"/)
      expect(await ui.find(held)).toBeUndefined()
      await ui.unmount()
    })

    // Held across going up a tier, onto a topic row: m there makes a session
    // for the item, named after it; with an item held, m no longer merges.
    test('into a new session under a topic', async ($, on) => {
      const calls = world(on, ledger)
      await start($)
      const ui = await openPane($)
      await ui.press({ key: itemRow })
      await ui.press({ key: 'move' })
      await ui.press({ key: 'up' })
      expect(await ui.find(held)).toBeDefined()

      await ui.press({ key: JSON.stringify({ row: 'topic', project: ROOT, topic: 'T-0001' }) })
      expect(await ui.find({ key: 'merge' })).toBeUndefined()
      expect((await ui.find({ key: 'move-here' }))?.text).toMatch(/move to a new session/)
      await ui.press({ key: 'move-here' })
      const made = calls.sql.find(sql => sql.includes('INSERT INTO sessions') && sql.includes('D-AAAA'))
      expect(made).toMatch(/"topic":"T-0001"/)
      expect(made).toMatch(/"name":"[A-Z][a-z]{2} \d+ · Old"/)
      await ui.unmount()
    })

    // The keys act on the row the focus ring is on: Tab onto an item, and m
    // holds it without the item being pressed first.
    test('on the row the focus ring is on', async ($, on) => {
      world(on, ledger)
      await start($)
      const ui = await openPane($)
      expect(await ui.find({ key: 'move' })).toBeUndefined()
      // As the person's Tab raises it: the event's own form, not the op's.
      await $.ui.focus({ component: 'Pane', requestId: 'ledger', element: itemRow, origin: { kind: 'person' } } as unknown as Parameters<
        Engine['ui']['focus']
      >[0])
      expect((await ui.find({ key: itemRow }))?.text).toMatch(/^▸/)
      await ui.press({ key: 'move' })
      expect(await ui.find(held)).toBeDefined()
      await ui.unmount()
    })

    // x lets the item go; with nothing held, m on a topic merges as before.
    test('cancelled, and merge when nothing is held', async ($, on) => {
      const calls = world(on, ledger)
      await start($)
      const ui = await openPane($)
      await ui.press({ key: itemRow })
      await ui.press({ key: 'move' })
      await ui.press({ key: 'cancel-move' })
      expect(await ui.find(held)).toBeUndefined()
      expect(calls.sql.some(sql => sql.includes('UPDATE items SET ledger_session'))).toBe(false)

      await ui.press({ key: 'up' })
      await ui.press({ key: JSON.stringify({ row: 'topic', project: ROOT, topic: 'T-0001' }) })
      expect(await ui.find({ key: 'merge' })).toBeDefined()
      await ui.unmount()
    })
  })

  // Clearing deletes ledger rows only: no bd command may run, whatever is
  // cleared.
  test('clearing a session asks first and never runs bd', async ($, on) => {
    const calls = world(on, unasked)
    await start($)

    const ui = await openPane($)
    await ui.press({ key: JSON.stringify({ row: 'session', project: ROOT, session: 'S-0001' }) })
    await ui.press({ key: 'clear' })
    expect((await ui.find({ type: 'Text', text: /^Clear session/ }))?.text).toMatch(/Beads in bd are untouched/)
    const before = calls.bd.length
    await ui.press({ key: 'confirm-clear' })
    expect(calls.sql.some(sql => sql.includes('DELETE FROM session_links') && sql.includes('"action":"cleared"'))).toBe(true)
    expect(calls.bd.length).toBe(before)
    await ui.unmount()
  })

  // A settled item can be cleared on its own, asked first, and never by
  // running bd; an outstanding one has no k, since d lets it go.
  test('k clears one settled item, asked first', async ($, on) => {
    const row = (id: string, status: string, settled: string | null) =>
      `{"project":"/work/repo","id":"${id}","ledger_session":"S-0001","kind":"bead","title":"Bead ${id}",` +
      `"status":"${status}","options":"[]","resolution":null,"source":"shell","promoted_to":null,"session_id":"s1",` +
      `"created_at":"2026-10-25T12:00:00.000Z","updated_at":"2026-10-25T12:00:00.000Z","settled_at":${settled === null ? 'null' : `"${settled}"`}}`
    const items = `[${row('ws-o1', 'open', null)},${row('ws-c1', 'closed', '2026-10-26T12:00:00.000Z')}]`
    const calls = world(on, sql => (sql.includes('FROM items\nORDER BY') ? items : unasked(sql)))
    await start($)
    const ui = await openPane($)
    await ui.press({ key: 'show done' })

    await ui.press({ key: JSON.stringify({ row: 'item', project: ROOT, id: 'ws-o1' }) })
    expect(await ui.find({ key: 'clear' })).toBeUndefined()

    await ui.press({ key: JSON.stringify({ row: 'item', project: ROOT, id: 'ws-c1' }) })
    await ui.press({ key: 'clear' })
    expect((await ui.find({ type: 'Text', text: /^Clear ws-c1/ }))?.text).toMatch(/A bead in bd is untouched/)
    await ui.press({ key: 'cancel-clear-item' })
    expect(await ui.find({ type: 'Text', text: /^Clear ws-c1/ })).toBeUndefined()
    expect(calls.sql.some(sql => sql.includes('DELETE FROM items') && sql.includes('ws-c1'))).toBe(false)

    await ui.press({ key: 'clear' })
    const before = calls.bd.length
    await ui.press({ key: 'confirm-clear-item' })
    expect(calls.sql.some(sql => sql.includes('DELETE FROM items') && sql.includes('"id":"ws-c1"'))).toBe(true)
    expect(calls.bd.length).toBe(before)
    await ui.unmount()
  })
})

describe('answering a decision from the pane', () => {
  /** An open decision row of the test session, as `load` reads it, with the answer `load` builds. */
  const decisionRow = (status: string, answer: string | null = null): string =>
    '{"project":"/work/repo","id":"D-A9Z6","ledger_session":"S-0001","kind":"decision","title":"Which way?",' +
    `"status":"${status}","options":"[\\"(a) Up\\",\\"(b) Down\\"]","resolution":null,"source":"tool","promoted_to":null,` +
    '"session_id":"s1","created_at":"2026-12-05T12:00:00.000Z","updated_at":"2026-12-05T12:00:00.000Z",' +
    `"settled_at":null,"answer":${answer === null ? 'null' : JSON.stringify(answer)}}`
  // December 5 where the test runs: the pane prints the reader's local day,
  // so a time fixed in UTC would be another day in some time zones.
  const ANSWERED_AT = new Date(2026, 11, 5, 12).toISOString()
  const ITEM = JSON.stringify({ row: 'item', project: ROOT, id: 'D-A9Z6' })
  const OPTION_B = `option ${ROOT} D-A9Z6 1`
  const ELSE = `option ${ROOT} D-A9Z6 else`
  // What only the script recording an answer holds; the load reads answered events too.
  const LOGGED = "'person', json_extract("

  /** A ledger holding the decision as `row` says, the session unasked; logging an answer finds it. */
  const holding = (row: string) => (sql: string): string =>
    sql.includes('FROM items\nORDER BY') ? `[${row}]` : sql.includes(LOGGED) ? '[{"item_id":"D-A9Z6"}]' : unasked(sql)

  /** Stands the prompt box in: what was submitted and filled, and the draft `read` answers. */
  const promptBox = (on: On, draft = '') => {
    const seen = { submitted: [] as { text: string; asUser?: true }[], filled: [] as { text: string; mode?: string }[] }
    on('prompt.submit', (_$, e) => {
      if (e.origin?.kind === 'plugin') seen.submitted.push({ text: e.text, asUser: e.origin.asUser })
      return { text: e.text }
    })
    on('prompt.read', () => ({ value: { text: draft, cursor: draft.length } }))
    on('prompt.fill', (_$, e) => {
      seen.filled.push({ text: e.text, mode: e.mode })
      return { isFilled: true }
    })
    return seen
  }

  // Pressing an option is the person answering: it reaches Claude at once,
  // in their own words, naming the decision, and the ledger records only
  // that it was answered; Claude decides whether it settles the decision.
  test('an option row sends the answer and leaves the decision open', async ($, on) => {
    const calls = world(on, holding(decisionRow('open')))
    const seen = promptBox(on)
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: ITEM })

    expect((await ui.find({ key: OPTION_B }))?.props.hotkey).toBe('2')
    expect(await ui.find({ key: ELSE })).toBeDefined()
    await ui.press({ key: OPTION_B })
    expect(seen.submitted).toEqual([
      {
        text: 'From the ledger pane: answering D-A9Z6 in repo › Unsorted › S-0001 "Oct 25", still open.\nQuestion: Which way?\nAnswer: (b) Down',
        asUser: true,
      },
    ])
    const logged = calls.sql.find(sql => sql.includes(LOGGED))
    expect(logged).toContain('"action":"answered","detail":"(b) Down"')
    expect(logged).toContain("status = 'open'")
    expect(calls.sql.some(sql => sql.includes('UPDATE items SET'))).toBe(false)
    await ui.unmount()
  })

  // An answer a hook refused never reached Claude, so the pane must not
  // say it awaits Claude.
  test('an answer a hook drops is not recorded', async ($, on) => {
    const calls = world(on, holding(decisionRow('open')))
    on('prompt.submit', () => ({ drop: 'blocked by a hook' }))
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: ITEM })
    await ui.press({ key: OPTION_B })

    expect(calls.sql.some(sql => sql.includes(LOGGED))).toBe(false)
    await ui.unmount()
  })

  // While a prompt of the pane's numbers its own choices, a digit must
  // press that choice, never send an answer.
  test('the options give up their digits while a prompt is open', async ($, on) => {
    world(on, holding(decisionRow('open')))
    promptBox(on)
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: ITEM })
    await ui.press({ key: 'resolve' })

    expect((await ui.find({ key: OPTION_B }))?.props.hotkey).toBeUndefined()
    expect((await ui.find({ key: OPTION_B }))?.props.label).toBe('2. (b) Down')
    await ui.unmount()
  })

  // A sent answer awaits Claude; the pane says so, so it is not sent twice.
  test('the detail shows the answer awaiting Claude', async ($, on) => {
    world(on, holding(decisionRow('open', `{"action":"answered","detail":"(b) Down","at":"${ANSWERED_AT}"}`)))
    promptBox(on)
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: ITEM })

    expect(await ui.find({ type: 'Text', text: 'Answered (b), Dec 5 · awaiting Claude' })).toBeDefined()
    await ui.unmount()
  })

  // A reply awaiting Claude shows what the person wrote, every line of it.
  test('the detail shows a reply awaiting Claude, whole', async ($, on) => {
    world(on, holding(decisionRow('open', `{"action":"replied","detail":"neither:\\nsideways","at":"${ANSWERED_AT}"}`)))
    promptBox(on)
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: ITEM })

    expect(await ui.find({ type: 'Text', text: 'Answered with a reply, Dec 5 · awaiting Claude' })).toBeDefined()
    expect(await ui.find({ type: 'Text', text: '  neither:' })).toBeDefined()
    expect(await ui.find({ type: 'Text', text: '  sideways' })).toBeDefined()
    await ui.unmount()
  })

  // A settled decision has nothing left to answer.
  test('a settled decision has no option rows', async ($, on) => {
    world(on, holding(decisionRow('resolved')))
    promptBox(on)
    await start($)
    const ui = await openPane($)
    await ui.press({ key: 'show done' })
    await ui.press({ key: ITEM })
    await ui.press({ key: ITEM })

    expect(await ui.find({ key: OPTION_B })).toBeUndefined()
    expect(await ui.find({ key: ELSE })).toBeUndefined()
    await ui.unmount()
  })

  // Something else… drafts a reply for the person to write, keeping what
  // they had typed, and records nothing until it is sent.
  test('Something else… drafts a reply after any draft, recording nothing', async ($, on) => {
    const calls = world(on, holding(decisionRow('open')))
    const seen = promptBox(on, 'half a thought')
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: ITEM })
    await ui.press({ key: ELSE })

    expect(seen.filled).toEqual([
      {
        text: '\nFrom the ledger pane: answering D-A9Z6 in repo › Unsorted › S-0001 "Oct 25", still open.\nQuestion: Which way?\nAnswer: ',
        mode: 'append',
      },
    ])
    expect(seen.submitted).toEqual([])
    expect(calls.sql.some(sql => sql.includes(LOGGED))).toBe(false)
    await ui.unmount()
  })

  // The drafted reply, once the person sends it, is recorded as their
  // answer, with no option; an ordinary prompt, or a plugin's, records none.
  test('a sent draft is recorded as a reply; another prompt is not', async ($, on) => {
    const calls = world(on, holding(decisionRow('open')))
    promptBox(on)
    await start($)
    await openPane($)

    const reply =
      'From the ledger pane: answering D-A9Z6 in repo › Unsorted › S-0001 "Oct 25", still open.\nQuestion: Which way?\nAnswer: sideways'
    await $.prompt.submit({ text: 'carry on', origin: { kind: 'composer' }, wait: true })
    await $.prompt.submit({ text: reply, origin: { kind: 'plugin', name: 'other' }, wait: true })
    expect(calls.sql.some(sql => sql.includes(LOGGED))).toBe(false)
    await $.prompt.submit({ text: reply, origin: { kind: 'composer' }, wait: true })
    const logged = calls.sql.find(sql => sql.includes(LOGGED))
    expect(logged).toContain('"action":"replied","detail":"sideways"')
  })
})

describe('the pane’s background', () => {
  const run = async ($: Engine, command: string) =>
    $.command.run({
      command,
      args: '',
      origin: { kind: 'composer' },
      presentation: { isFullscreen: false, columns: 80 },
    } as Parameters<Engine['command']['run']>[0])

  /** Stands the world in around a pane open or not, and returns the background of each open. */
  const surface = (on: On, isUp = false): (string | undefined)[] => {
    const pane: PaneSurface = { isUp, painted: [] }
    world(on, empty, undefined, undefined, pane)
    return pane.painted
  }

  test('is opaque unless the option says otherwise', async ($, on) => {
    const painted = surface(on)
    await start($)
    await run($, 'ledger')
    expect(painted).toEqual([undefined])
  })

  test('/ledger-background repaints an open pane, and back', { options: { background: 'transparent' } }, async ($, on) => {
    const painted = surface(on)
    await start($)
    await run($, 'ledger')
    expect((await run($, 'ledger-background')).text).toContain('opaque')
    expect((await run($, 'ledger-background')).text).toContain('transparent')
    expect(painted).toEqual(['transparent', undefined, 'transparent'])
  })

  // Toggling must not open a pane the person has closed.
  test('/ledger-background with the pane closed waits for the next /ledger', async ($, on) => {
    const painted = surface(on)
    await start($)
    await run($, 'ledger-background')
    expect(painted).toEqual([])
    await run($, 'ledger')
    expect(painted).toEqual(['transparent'])
  })

  // Changing the option loads the plugin again under the open pane.
  test('a load under an open pane gives it the option’s background', { options: { background: 'transparent' } }, async ($, on) => {
    const painted = surface(on, true)
    await start($)
    expect(painted).toEqual(['transparent'])
  })
})
