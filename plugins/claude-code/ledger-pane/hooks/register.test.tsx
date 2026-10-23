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

/** What the stood-in tools were asked: each SQL script, and each `bd` argv. */
type Calls = { sql: string[]; bd: { argv: readonly string[]; cwd: string | undefined }[] }

/**
 * Stands the session, `sqlite3` and `bd` in. `sqlite` answers each script
 * (stdout, or null for a failure); `bd` answers each `bd` argv.
 */
function world(
  on: On,
  sqlite: (sql: string) => string | null,
  bd: (argv: readonly string[]) => string = () => '',
): Calls {
  const calls: Calls = { sql: [], bd: [] }
  on('session.start', (_$, e) => ({ cwd: e.cwd }))
  on('ui.log', () => ({ value: undefined }))
  on('session.id', () => ({ value: 's1' }))
  on('session.repo', () => ({ value: { root: ROOT, remote: null, internal: false, name: null } }))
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
      const answer = sqlite(sql)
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

/** A database that accepts every script and holds nothing. */
const empty = (): string => ''

const start = ($: Engine) => $.session.start({ cwd: ROOT, surface: 'terminal', isInteractive: true })

/**
 * Calls the plugin's own tool. The generated tool types list a plugin's
 * registered tool only once that plugin has loaded, so the input is cast.
 */
const callLedger = ($: Engine, input: Readonly<Record<string, unknown>>) =>
  $.tool.call({ tool: TOOL, ...input } as unknown as Parameters<Engine['tool']['call']>[0])

describe('a broken database', () => {
  // The ledger is an aid; when it cannot write, the session's own work must
  // go on exactly as without it, and the person must be able to see why.
  test('never touches a tool call, refuses its own tool, and says why in the pane', async ($, on) => {
    world(on, () => null)
    on('tool.call', { tool: 'Bash' }, () => ({ result: { stdout: '✓ Created issue: probe-1z1 — x', stderr: '', interrupted: false } }))
    await start($)

    const ran = await $.tool.call({ tool: 'Bash', command: 'bd create --title=x --description=y' })
    expect(ran.deny).toBeUndefined()
    expect((ran.result as { stdout: string }).stdout).toBe('✓ Created issue: probe-1z1 — x')

    const refused = await callLedger($, { action: 'list' })
    expect(refused.deny).toMatch(/unavailable/)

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
  // the title bd show gives, asked in the project's own folder.
  test('a bd create is tracked from its output', async ($, on) => {
    const calls = world(on, empty, argv =>
      argv[1] === 'config' ? 'probe\n' : '[{"id":"probe-1z1","title":"First probe","status":"open"}]',
    )
    on('tool.call', { tool: 'Bash' }, () => ({
      result: { stdout: '✓ Created issue: probe-1z1 — First probe\n', stderr: '', interrupted: false },
    }))
    await start($)

    await $.tool.call({ tool: 'Bash', command: 'bd create --title="First probe" --description=x' })
    expect(calls.bd.at(-1)).toEqual({ argv: ['bd', 'show', '--json', 'probe-1z1'], cwd: ROOT })
    const tracked = calls.sql.find(sql => sql.includes("'bead'") && sql.includes('probe-1z1'))
    expect(tracked).toMatch(/First probe/)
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
})
