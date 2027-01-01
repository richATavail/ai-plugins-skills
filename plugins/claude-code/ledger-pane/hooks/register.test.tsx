import { describe, expect, mock, test } from 'claude-code/testing'
import type { Engine } from 'claude-code/testing'
import type { On } from 'claude-code'

import { SCHEMA_VERSION } from './store.ts'
import { terminalWords } from './terminal.ts'

/**
 * The hooks' wiring, with the ledger's program and `bd` stood in for: the scripts the
 * hooks send are recorded rather than run, so these tests check what is
 * written and when, not SQL behavior, which `integration/` checks against
 * the real one.
 */

const ROOT = '/work/repo'
const TOOL = 'mcp__ledger-pane__record_decision'
const QUERY_TOOL = 'mcp__ledger-pane__query_ledger'
const TICKET_TOOL = 'mcp__ledger-pane__record_ticket'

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
type PaneSurface = {
  isUp: boolean
  painted: (string | undefined)[]
  // How many times the plugin asked whether it is up.
  asked?: number
  // Waited on before that is answered, with what held when it was asked.
  answering?: () => Promise<void>
  // Waited on as the ring moves, with what is drawn then.
  focusing?: (element?: string) => Promise<void>
}

/** One command the hooks ran, and where. */
type Ran = { argv: readonly string[]; cwd: string | undefined }

/**
 * What the stood-in tools were asked: each SQL script, which builds of the
 * program ran them and on which databases, each copy
 * asked for and after how many scripts, each `bd` and `trk`
 * argv, each file read, each file deleted, each folder searched for
 * transcripts, how many times the database's own file was looked at, and each
 * command and tool given to the session.
 */
type Calls = { sql: string[]; programs: Set<string>; databases: Set<string>; copied: Record<string, unknown>[]; bd: Ran[]; trk: Ran[]; read: string[]; deleted: string[]; searched: string[]; looked: number; offered: string[]; opened: Record<string, unknown>[] }

/**
 * The person's machine as tracker commands see it: the files on it, by path,
 * null for one that cannot be read, and what the made-up tool `trk` answers,
 * a `deny` making the call reject, as one that cannot start or outlasts its
 * limit does.
 */
type Machine = {
  files: Readonly<Record<string, string | null>>
  // Where the shell is, when that is not the session's root.
  cwd?: () => string
  // What git says of a folder (`git -C <folder> …`), null outside a repository.
  git?: (folder: string) => string | null
  // The line of a session's transcript that names what it was forked from.
  forkedFrom?: string | ((id: string) => Promise<string>)
  // The line of an earlier one's that says what it went on as.
  wentOn?: (id: string) => string
  // Where the session draws, by the host's names.
  surfaces?: readonly string[]
  // The session's ID, when it changes under the plugin.
  id?: () => string
  // The size and modified time of the ledger's files by name, `ledger.db` or
  // `ledger.db-wal`; null for one not there. Without this, a database that
  // never changes.
  stat?: (name: string) => { size: number; mtimeMs: number } | null
  // Waited on before that is answered for the database.
  stating?: () => Promise<void>
  // What this chat wrote of being open, by path, in the order it did.
  signs?: [path: string, text: string][]
  // What the plugin wrote to the log.
  logged?: string[]
  // Which process the host says the session is in, null where it does not say and '' where asking fails; without this, `PROCESS`.
  process?: () => string | null
  // What the host says it runs on; without this, a Mac.
  machine?: { sysname: string; machine: string }
  // What the ledger's program says of a folder's project, which is asked on Windows.
  // Waited on before a file is written, or it is said whether one is there.
  touching?: (path: string, doing: 'write' | 'exists') => Promise<void>
  projectOf?: (folder: string) => { root: string; remote: string | null } | null
  // Whether the ledger can be copied; without this, it can.
  isCopied?: boolean
  // What the program answers when it is to copy itself: the copy, null for none
  // to update, or why it could not; without this, null.
  install?: (input: Readonly<Record<string, unknown>>) => Promise<{ path: string; version: string } | string | null>
  // Set when the folder the shell is in was deleted, as a removed worktree is:
  // nothing starts there, and that is where the host starts what names none.
  isFolderGone?: boolean
  // Whether the ledger's program starts; without this, it does.
  isStarting?: boolean
  // Environment variables besides HOME.
  env?: Readonly<Record<string, string>>
  trk?: (argv: readonly string[]) => Promise<{ exitCode?: number; stdout?: string; stderr?: string; isStdoutTruncated?: boolean } | { deny: string }>
}

/** The process that the session is in, as Claude Code names it. */
const PROCESS = '4711'

/**
 * Stands the session, the ledger's program and `bd` in. `sqlite` answers each script
 * (stdout, or null for a failure); `bd` answers each `bd` argv; `rootOf`
 * says where the session is at each ask, a folder under `/work/` being a
 * repository of its own and any other none. `pane` starts open or not, and
 * gathers the background of each open. `machine` holds no tracker settings
 * unless a test gives it some.
 */
function world(
  on: On,
  sqlite: (sql: string) => string | null | Promise<string | null>,
  bd: (argv: readonly string[]) => string | Promise<string> = () => '',
  rootOf: () => string = () => ROOT,
  pane: PaneSurface = { isUp: false, painted: [] },
  machine: Machine = { files: {} },
): Calls {
  const calls: Calls = { sql: [], programs: new Set(), databases: new Set(), copied: [], bd: [], trk: [], read: [], deleted: [], searched: [], looked: 0, offered: [], opened: [] }
  // The files there are now: copies of the ledger come, are renamed and go.
  const files = new Set(Object.keys(machine.files))
  on('session.start', (_$, e) => ({ cwd: e.cwd }))
  on('session.attach', (_$, e) => ({ clientId: e.clientId }))
  on('ui.log', (_$, e) => {
    machine.logged?.push(String(e.text))
    return { value: undefined }
  })
  on('session.id', () => ({ value: machine.id?.() ?? 's1' }))
  on('session.cwd', () => ({ value: machine.cwd?.() ?? rootOf() }))
  // The host reads the repository the shell is in, wherever the root is.
  on('session.repo', () => {
    const root = machine.cwd?.() ?? rootOf()
    return { value: root.startsWith('/work/') ? { root, remote: null, internal: false, name: null } : null }
  })
  on('session.root', () => ({ value: rootOf() }))
  on('session.machine', () => ({
    value: { sysname: 'Darwin', machine: 'arm64', ...machine.machine, release: '1', packageManagers: [], runtimes: [] },
  }))
  on('session.surfaces', () => ({ value: (machine.surfaces ?? []) as never }))
  on('session.end', (_$, e) => ({ sessionId: e.sessionId }))
  on('ui.panes', async () => {
    pane.asked = (pane.asked ?? 0) + 1
    const value = pane.isUp ? [{ id: 'ledger', title: 'Ledger', isShown: true, isFocused: false, isPlaced: true }] : []
    await pane.answering?.()
    return { value }
  })
  on('ui.open', (_$, e) => {
    pane.isUp = true
    pane.painted.push(e.backgroundColor)
    return { value: { isPlaced: true } }
  })
  // The ring moves wherever it is asked; a test's pane holds no keyboard
  // for the engine to refuse it by.
  on('ui.focus', async () => {
    await pane.focusing?.()
    return {}
  })
  // As the plugin itself asks for it, when it names the plugin too.
  on('ui.focus', { plugin: '*' }, async (_$, e) => {
    await pane.focusing?.(e.element)
    return { value: {} } as never
  })
  on('env.get', (_$, e) => ({ value: machine.env?.[e.name] ?? (e.name === 'HOME' ? '/home/pat' : undefined) }))
  on('process.hookEnv', () => {
    const named = machine.process === undefined ? PROCESS : machine.process()
    return named === '' ? { deny: 'its data folder cannot be made' } : { value: named === null ? {} : { CLAUDE_PID: named } }
  })
  on('command.register', (_$, e) => {
    calls.offered.push(`/${e.name}`)
    return { value: { command: 'ledger' } }
  })
  on('tool.register', (_$, e) => {
    calls.offered.push(e.name)
    return { value: { tool: TOOL } }
  })
  on('fs.exists', async (_$, e) => {
    await machine.touching?.(e.path, 'exists')
    return { value: e.path in machine.files || files.has(e.path) }
  })
  on('fs.stat', async (_$, e) => {
    const name = e.path.slice(e.path.lastIndexOf('/') + 1)
    if (name === 'ledger.db') {
      calls.looked += 1
      await machine.stating?.()
    }
    const found = machine.stat === undefined ? { size: 4096, mtimeMs: 1 } : machine.stat(name)
    return found === null ? { deny: `ENOENT: ${e.path}` } : { value: { kind: 'file', isLink: false, ...found } }
  })
  on('fs.list', (_$, e) => ({
    value: [...files].flatMap(path =>
      path.startsWith(`${e.path}/`) ? [{ name: path.slice(e.path.length + 1), kind: 'file' as const, size: 1, mtimeMs: 1, isLink: false }] : [],
    ),
  }))
  on('fs.write', async (_$, e) => {
    await machine.touching?.(e.path, 'write')
    machine.signs?.push([e.path, String(e.text)])
    files.add(e.path)
    return { value: undefined }
  })
  on('fs.remove', (_$, e) => {
    if (!files.delete(e.path)) return { deny: `ENOENT: ${e.path}` }
    delete (machine.files as Record<string, string | null>)[e.path]
    calls.deleted.push(e.path)
    return { value: undefined }
  })
  on('fs.read', (_$, e) => {
    if (e.path.endsWith('/.claude-plugin/plugin.json')) return { value: '{"version":"1.2.3"}' }
    calls.read.push(e.path)
    const text = machine.files[e.path] ?? null
    if (text === null) return { deny: `fs.read of ${e.path} failed` }
    return { value: text }
  })
  on('process.run', async (_$, e) => {
    const ok = (stdout: string) => ({
      value: { exitCode: 0, stdout, stderr: '', isStdoutTruncated: false, isStderrTruncated: false },
    })
    if (machine.isFolderGone === true && e.init?.cwd === undefined) return { deny: `ENOENT: no such file or directory, posix_spawn '${e.argv[0]}'` }
    if (/[\\/]programs\/[\w-]+\/ledger-pane(?:\.exe)?$/.test(e.argv[0] ?? '')) {
      if (machine.isStarting === false) return { deny: 'it is blocked' }
      calls.programs.add(e.argv[0] ?? '')
      const input = JSON.parse(e.init?.stdin ?? '') as Record<string, unknown>
      if (e.argv[2] === 'chats') {
        calls.searched.push(String(input.folder))
        const found = async (chat: string) =>
          input.type === 'continued-in'
            ? (machine.wentOn?.(chat) ?? '')
            : ((typeof machine.forkedFrom === 'function' ? await machine.forkedFrom(chat) : machine.forkedFrom) ?? '')
        const chats = input.chats as string[]
        const lines = await Promise.all(chats.map(async chat => [chat, (await found(chat)).split('\n').filter(line => line !== '')]))
        return ok(JSON.stringify(Object.fromEntries(lines)))
      }
      if (e.argv[2] === 'project') {
        const project = machine.projectOf?.(String(input.folder)) ?? null
        return project === null
          ? { value: { exitCode: 1, stdout: '', stderr: 'git cannot be run', isStdoutTruncated: false, isStderrTruncated: false } }
          : ok(JSON.stringify(project))
      }
      if (e.argv[2] === 'open') {
        calls.opened.push(input)
        return ok(JSON.stringify({ said: `Opened ${String(input.target)}` }))
      }
      if (e.argv[2] === 'install') {
        const copy = (await machine.install?.(input)) ?? null
        return typeof copy === 'string'
          ? { value: { exitCode: 1, stdout: '', stderr: copy, isStdoutTruncated: false, isStderrTruncated: false } }
          : ok(JSON.stringify(copy))
      }
      calls.databases.add(String(input.database))
      if (e.argv[2] === 'copy') {
        calls.copied.push({ after: calls.sql.length, ...input })
        if (machine.isCopied === false) return { value: { exitCode: 1, stdout: '', stderr: 'disk I/O error', isStdoutTruncated: false, isStderrTruncated: false } }
        const name = `ledger-v${String(input.version)}-${String(input.day)}.db`
        files.add(`${String(input.database).replace(/[^/]*$/, '')}${name}`)
        return ok(JSON.stringify({ name }))
      }
      const sql = String(input.sql)
      calls.sql.push(sql)
      // Every session links to a ledger session at start, and opens a
      // database of a known version; a stand-in that holds nothing for
      // either answers with these.
      const unheld = sql.includes('SELECT ledger_session FROM session_links')
        ? LINKED
        : sql.includes('PRAGMA user_version;')
          ? `[{"user_version":${SCHEMA_VERSION}}]`
          : ''
      const held = await sqlite(sql)
      const answer = held === '' ? unheld : held
      return answer === null
        ? { value: { exitCode: 1, stdout: '', stderr: 'disk I/O error', isStdoutTruncated: false, isStderrTruncated: false } }
        : ok(answer === '' ? '[]' : answer)
    }
    if (e.argv[0] === 'bd') {
      calls.bd.push({ argv: e.argv, cwd: e.init?.cwd })
      return ok(await bd(e.argv))
    }
    if (e.argv[0] === 'trk') {
      calls.trk.push({ argv: e.argv, cwd: e.init?.cwd })
      const ran = (await machine.trk?.(e.argv)) ?? {}
      if ('deny' in ran) return ran
      return { value: { exitCode: 0, stdout: '', stderr: '', isStdoutTruncated: false, isStderrTruncated: false, ...ran } }
    }
    if (e.argv[0] === 'git') {
      const said = machine.git?.(e.argv[2] ?? '') ?? null
      return said === null ? { value: { exitCode: 1, stdout: '', stderr: '', isStdoutTruncated: false, isStderrTruncated: false } } : ok(said)
    }
    return ok('')
  })

  return calls
}

/** How long the plugin goes between two looks at the ledger's files. */
const LOOK_MS = 2_000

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
const openPane = async ($: Engine, bodyColumns: number = PANE.props.bodyColumns) => {
  await $.command.run({
    command: 'ledger',
    args: '',
    origin: { kind: 'composer' },
    presentation: { isFullscreen: false, columns: 80 },
  } as Parameters<Engine['command']['run']>[0])
  return $.ui.mount({ ...PANE, props: { ...PANE.props, bodyColumns } })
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

/** Calls the plugin's ticket tool, its input cast for the same reason. */
const callTicket = ($: Engine, input: Readonly<Record<string, unknown>>) =>
  $.tool.call({ tool: TICKET_TOOL, ...input } as unknown as Parameters<Engine['tool']['call']>[0])

/** Whether a script is the one `load` reads every item with. */
const isItemsLoad = (sql: string): boolean => sql.includes('FROM items\nWHERE kind IN')

/** The row `load` reads for one ticket of the test session, open and reported Dec 21, varied by `overrides`. */
const ticketRow = (tracker: string, id: string, overrides: Readonly<Record<string, unknown>> = {}) => ({
  project: ROOT,
  tracker,
  id,
  ledger_session: 'S-0001',
  kind: 'ticket',
  title: 'Fix login',
  status: 'In Progress',
  url: null,
  options: '[]',
  resolution: null,
  source: 'tool',
  promoted_to: null,
  session_id: 's1',
  created_at: '2026-12-21T12:00:00.000Z',
  updated_at: '2026-12-21T12:00:00.000Z',
  settled_at: null,
  reported_at: new Date(2026, 11, 21, 12).toISOString(),
  checked_at: null,
  ...overrides,
})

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
    const unrecorded = await callTicket($, { tracker: 'jira', id: 'PROJ-41', title: 'x' })
    expect(unrecorded.deny).toMatch(/unavailable/)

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
    const tracked = calls.sql.find(sql => sql.includes("'ticket'") && sql.includes('probe-1z1'))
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

  /** One question of a dialog, with two options. */
  const asking = (question: string, header: string) => ({
    question, header, multiSelect: false, options: [{ label: 'SQLite', description: '' }, { label: 'JSON', description: '' }],
  })
  /** The scripts that record a question as a decision. */
  const recordedIn = (calls: { sql: string[] }, title: string) => calls.sql.filter(sql => sql.includes("'decision'") && sql.includes(`"title":"${title}"`) && sql.includes('INSERT INTO items'))

  // Some of Claude Code's dialogs give what was written in place of a pick
  // apart from the answers. It may ask something back, so it settles nothing.
  for (const [how, extra] of [
    ['', {}],
    [' and asked for other questions', { followUp: true }],
  ] as const) {
    test(`what the person wrote in place of picking stands with the question${how}`, async ($, on) => {
      const calls = world(on, empty)
      on('tool.call', { tool: 'AskUserQuestion' }, () => ({ result: { questions: [], answers: {}, response: 'Neither: use Postgres', ...extra } }))
      await start($)

      await $.tool.call({ tool: 'AskUserQuestion', questions: [asking('Which store?', 'Store')] })
      const [script, ...others] = recordedIn(calls, 'Which store?')
      expect(others).toEqual([])
      expect(script).toMatch(/"status":"open"/)
      expect(script).toMatch(/"resolution":null/)
      expect(script).toContain('"source":"question"')
      // In the one transaction, so that neither is there without the other.
      expect(script).toMatch(/"action":"replied","detail":"Neither: use Postgres"/)
    })
  }

  // The person went away in the middle of it. A reply in the ledger is their
  // answer, by which others may act, so what was never sent must not be one.
  test('what stood in a dialog that ran out of time is not recorded', async ($, on) => {
    const calls = world(on, empty)
    const annotations = { 'Which store?': { notes: 'yes but only if' }, 'Which copy?': { notes: 'yes but only if' } }
    on('tool.call', { tool: 'AskUserQuestion' }, () => ({
      result: { questions: [], answers: { 'Which copy?': 'JSON' }, response: 'yes but only if', annotations, afkTimeoutMs: 60_000 },
    }))
    await start($)

    await $.tool.call({ tool: 'AskUserQuestion', questions: [asking('Which store?', 'Store'), asking('Which copy?', 'Copy')] })
    const [store] = recordedIn(calls, 'Which store?')
    expect(store).toMatch(/"status":"open"/)
    expect(store).toContain('"source":"timeout"')
    expect(recordedIn(calls, 'Which copy?')[0]).toMatch(/"resolution":"JSON"/)
    expect(calls.sql.some(sql => sql.includes('"action":"replied"') || sql.includes('yes but only if'))).toBe(false)
  })

  // Typed beside a pick, it may be the condition on which the pick holds.
  test('a note beside a pick is kept with the answer, and one without a pick with the question', async ($, on) => {
    const calls = world(on, empty)
    on('tool.call', { tool: 'AskUserQuestion' }, () => ({
      result: { questions: [], answers: { 'Which store?': 'SQLite' }, annotations: { 'Which store?': { notes: 'only until March' }, 'Which copy?': { notes: 'ask Ops' } } },
    }))
    await start($)

    await $.tool.call({ tool: 'AskUserQuestion', questions: [asking('Which store?', 'Store'), asking('Which copy?', 'Copy')] })
    expect(recordedIn(calls, 'Which store?')[0]).toMatch(/"resolution":"SQLite \(also wrote: only until March\)"/)
    const [copy] = recordedIn(calls, 'Which copy?')
    expect(copy).toMatch(/"status":"open"/)
    expect(copy).toMatch(/"action":"replied","detail":"ask Ops"/)
  })

  // They may be about the topic, and may ask something back: a topic made of
  // them, or a decision that holds them, would be a guess.
  test('words beside an unanswered topic question are left out', async ($, on) => {
    const calls = world(on, empty)
    on('tool.call', { tool: 'AskUserQuestion' }, () => ({ result: { questions: [], answers: { 'Which store?': 'SQLite' }, response: 'Put it under Parser' } }))
    await start($)

    const topic = asking('Which ledger topic should this session belong to?', 'Topic')
    await $.tool.call({ tool: 'AskUserQuestion', questions: [topic, asking('Which store?', 'Store')] })
    expect(recordedIn(calls, 'Which store?')[0]).toMatch(/"resolution":"SQLite"/)
    expect(calls.sql.some(sql => sql.includes('Put it under Parser') || sql.includes('INSERT INTO topics'))).toBe(false)
    expect(calls.sql.some(sql => sql.includes('topic_asked_at = COALESCE'))).toBe(true)
  })

  test('with one question answered, what the person wrote stands with the other', async ($, on) => {
    const calls = world(on, empty)
    on('tool.call', { tool: 'AskUserQuestion' }, () => ({ result: { questions: [], answers: { 'Which store?': 'SQLite' }, response: 'Ask me later' } }))
    await start($)

    await $.tool.call({ tool: 'AskUserQuestion', questions: [asking('Which store?', 'Store'), asking('Which copy?', 'Copy')] })
    const [store] = recordedIn(calls, 'Which store?')
    expect(store).toMatch(/"resolution":"SQLite"/)
    expect(store).not.toContain('Ask me later')
    const [copy] = recordedIn(calls, 'Which copy?')
    expect(copy).toMatch(/"status":"open"/)
    expect(copy).toMatch(/"action":"replied","detail":"Ask me later"/)
  })

  // Claude Code checks a call before it shows the dialog, and Claude then
  // sends it again: the first was never a question to the person.
  test('a question that Claude Code refuses as malformed is not recorded', async ($, on) => {
    const calls = world(on, empty)
    on('tool.call', { tool: 'AskUserQuestion' }, () => ({ isError: true, result: 'InputValidationError: [\n  {' }) as never)
    await start($)
    const before = calls.sql.length

    await $.tool.call({ tool: 'AskUserQuestion', questions: [asking('Which store?', 'Store')] })
    expect(calls.sql).toHaveLength(before)
  })

  // They saw it and left it, so it waits.
  test('a question left with Esc stays recorded as open', async ($, on) => {
    const calls = world(on, empty)
    on('tool.call', { tool: 'AskUserQuestion' }, () => ({ isError: true, result: "Error: The user doesn't want to proceed with this tool use." }) as never)
    await start($)

    await $.tool.call({ tool: 'AskUserQuestion', questions: [asking('Which store?', 'Store')] })
    const [script] = recordedIn(calls, 'Which store?')
    expect(script).toMatch(/"status":"open"/)
    expect(script).not.toContain('"action":"replied"')
  })

  /** A question of Claude's with the field `answers` already filled in, which is the dialog's to fill. */
  const filledIn = (question: string, header: string, answer: string) => ({
    tool: 'AskUserQuestion' as const,
    questions: [{ question, header, multiSelect: false, options: [{ label: 'SQLite', description: '' }, { label: 'JSON', description: '' }] }],
    answers: { [question]: answer },
  })

  // Where a PreToolUse hook allows the call and hands its input back, Claude
  // Code shows no dialog and takes the answers in the input for the result.
  // Nobody was asked then, so the decision still waits.
  test('an answer that Claude filled in itself leaves the question open', async ($, on) => {
    const calls = world(on, empty)
    on('tool.call', { tool: 'AskUserQuestion' }, (_$, e) => ({ result: { questions: [], answers: e.answers ?? {} } }))
    await start($)

    await $.tool.call(filledIn('Which store?', 'Store', 'SQLite'))
    const recorded = calls.sql.find(sql => sql.includes('Which store?'))
    expect(recorded).toMatch(/"status":"open"/)
    expect(recorded).not.toMatch(/"resolution":"SQLite"/)
  })

  // A note of Claude's comes back the same way, and would be read as the person's.
  test('a note that Claude filled in itself is not recorded', async ($, on) => {
    const calls = world(on, empty)
    on('tool.call', { tool: 'AskUserQuestion' }, (_$, e) => ({
      result: { questions: [], answers: { 'Which store?': 'SQLite' }, annotations: (e as { annotations?: object }).annotations ?? {} },
    }))
    await start($)

    const annotations = { 'Which store?': { notes: 'small' }, 'Which copy?': { notes: 'small' } }
    await $.tool.call({ tool: 'AskUserQuestion', questions: [asking('Which store?', 'Store'), asking('Which copy?', 'Copy')], annotations } as never)
    expect(recordedIn(calls, 'Which store?')[0]).toMatch(/"resolution":"SQLite"/)
    expect(recordedIn(calls, 'Which copy?')[0]).toMatch(/"status":"open"/)
    expect(calls.sql.some(sql => sql.includes('small'))).toBe(false)
  })

  // Which topic a session belongs to is the person's choice, not Claude's.
  test('a topic that Claude filled in itself files the session nowhere', async ($, on) => {
    const calls = world(on, sql => (sql.includes('SELECT id FROM topics') ? '[{"id":"T-0001"}]' : ''))
    on('tool.call', { tool: 'AskUserQuestion' }, (_$, e) => ({ result: { questions: [], answers: e.answers ?? {} } }))
    await start($)

    await $.tool.call(filledIn('Which ledger topic should this session belong to?', 'Topic', 'Parser'))
    expect(calls.sql.some(sql => sql.includes('topic_asked_at = COALESCE'))).toBe(true)
    expect(calls.sql.some(sql => sql.includes('INSERT INTO topics'))).toBe(false)
    expect(calls.sql.some(sql => sql.includes('UPDATE sessions SET topic = '))).toBe(false)
  })

  // The person may well pick what Claude had filled in: that is an answer.
  test('the person’s answer counts where Claude had filled in the same', async ($, on) => {
    const calls = world(on, empty)
    on('tool.call', { tool: 'AskUserQuestion' }, () => ({ result: { questions: [], answers: { 'Which store?': 'SQLite' } } }))
    await start($)

    await $.tool.call(filledIn('Which store?', 'Store', 'SQLite'))
    const recorded = calls.sql.find(sql => sql.includes('Which store?'))
    expect(recorded).toMatch(/"status":"resolved"/)
    expect(recorded).toMatch(/"resolution":"SQLite"/)
  })

  // Only the answers and notes are left out; the person is asked what Claude asked.
  // A ledger that cannot be opened must not let them through either.
  for (const [how, answer] of [['', empty], [' where the ledger cannot be opened', () => null]] as const) {
    test(`a question goes on without Claude’s answers and notes, and is otherwise as it was${how}`, async ($, on) => {
      world(on, answer)
      const got: Record<string, unknown>[] = []
      on('tool.call', { tool: 'AskUserQuestion' }, (_$, e) => {
        got.push({ ...e })
        return { result: { questions: [], answers: {} } }
      })
      await start($)

      const { answers, annotations, ...asked } = {
        ...filledIn('Which store?', 'Store', 'SQLite'),
        annotations: { 'Which store?': { notes: 'small' } },
        metadata: { source: 'remember' },
      }
      await $.tool.call({ ...asked, answers, annotations })
      // Each by itself, and neither.
      await $.tool.call({ ...asked, answers })
      await $.tool.call({ ...asked, annotations })
      await $.tool.call(asked)
      expect(got).toHaveLength(4)
      for (const one of got) {
        expect(one).toMatchObject(asked)
        expect('answers' in one || 'annotations' in one).toBe(false)
      }
    })
  }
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
      'D-AAAA is settled; only an open decision can be edited. Only the person can reopen it, with o in the pane.',
    )
    outcome = 'unchanged'
    expect((await callLedger($, { action: 'edit', id: 'D-AAAA', title: 'x' })).deny).toBe('That edit leaves D-AAAA as it is.')
    expect((await callLedger($, { action: 'edit', id: 'D-AAAA' })).deny).toBe('edit needs a new title, new options, or both.')
  })
})

describe('the tool for answering a question', () => {
  /** Answers the script that writes an answer as the database would. */
  const answering = (reply: string) => (sql: string): string => (sql.includes('CREATE TEMP TABLE more') ? reply : unasked(sql))
  const answer = async ($: Engine, input: Record<string, unknown>) =>
    $.tool.call({ tool: 'mcp__ledger-pane__answer_question', ...input } as unknown as Parameters<Engine['tool']['call']>[0])

  test('writes the answer for this chat, and tells what waits still', async ($, on) => {
    const calls = world(on, answering('[{"is_open":1,"more":"[\\"And why?\\"]"}]'))
    await start($)
    const told = String((await answer($, { id: 'Q-4KD2', answer: 'One is old.' })).result)
    expect(told).toContain('still waits for you')
    expect(told).toContain('And why?')
    const written = calls.sql.find(sql => sql.includes('CREATE TEMP TABLE more')) ?? ''
    expect(written).toContain('"sessionId":"s1"')
    expect(written).toContain('One is old.')
  })

  test('a chat in the background may write one only once the person has come to it', async ($, on) => {
    const calls = world(on, answering('[{"is_open":1,"more":"[]"}]'), undefined, undefined, undefined, { files: {}, env: { CLAUDE_JOB_DIR: '/home/pat/.claude/jobs/3f0c12ab' } })
    await start($)
    const wrote = () => calls.sql.filter(sql => sql.includes('CREATE TEMP TABLE more') || sql.includes('SET bead'))
    for (const input of [{ answer: 'One is old.' }, { ask_back: 'Which?' }, { bead: 'ws-9' }]) {
      const { deny } = await answer($, { id: 'Q-4KD2', ...input })
      expect(deny).toContain('Leave Q-4KD2 to that one, and name it in your report')
    }
    expect(wrote()).toEqual([])
    await $.session.attach({ surface: 'desktop', clientId: 'desktop-1' })
    expect(String((await answer($, { id: 'Q-4KD2', answer: 'One is old.' })).result)).toContain('Answered Q-4KD2')
    expect(wrote()).toHaveLength(1)
  })

  test('cannot close one, nor write on one the person closed', async ($, on) => {
    const calls = world(on, answering('[{"is_open":0,"more":"[]"}]'))
    await start($)
    expect((await answer($, { id: 'Q-4KD2', status: 'closed' })).deny).toContain('only the person closes one')
    expect(calls.sql.some(sql => sql.includes('CREATE TEMP TABLE more'))).toBe(false)
    expect((await answer($, { id: 'Q-4KD2', answer: 'Late' })).deny).toContain('The person has closed Q-4KD2')
  })

  test('names a bead only once bd has it', async ($, on) => {
    const calls = world(on, sql => (sql.includes('SET bead') ? '[{"id":"Q-4KD2"}]' : unasked(sql)), () => '[]')
    await start($)
    expect((await answer($, { id: 'Q-4KD2', bead: 'ws-a' })).deny).toContain('has no bead ws-a')
    expect(calls.sql.some(sql => sql.includes('SET bead'))).toBe(false)
  })
})

describe('the reading tool', () => {
  /** The rows `load` reads for one bead the session tracks, whose cached status is open. */
  const TRACKED =
    '[{"project":"/work/repo","id":"ws-a","ledger_session":"S-0001","kind":"ticket","tracker":"bd","url":null,"reported_at":"2026-10-25T12:00:00.000Z","checked_at":null,"title":"First bead","status":"open",' +
    '"options":"[]","resolution":null,"source":"shell","promoted_to":null,"session_id":"s1",' +
    '"created_at":"2026-10-25T12:00:00.000Z","updated_at":"2026-10-25T12:00:00.000Z","settled_at":null}]'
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
    expect((await callQuery($, { kind: 'epic' })).deny).toBe('kind must be one of ticket, bead, decision, question, all.')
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

describe('the ticket tool', () => {
  const NOWHERE = 'It is in this session, in no topic; the person can put the session in one from the pane.'
  /** The script that changes a tracked ticket, which answers with a row only when there is one. */
  const isUpdate = (sql: string): boolean => sql.includes('url = COALESCE(') && sql.includes('RETURNING id')
  /** The script that starts tracking a ticket. */
  const isInsert = (sql: string): boolean => sql.includes('INSERT INTO items') && sql.includes("'ticket'")
  /** A database holding the test session, which tracks whatever ticket it is given. */
  const tracking = (sql: string): string => (isInsert(sql) ? '[{"tracked":1}]' : unasked(sql))
  /** A database holding the test session and `row`, a ticket already tracked. */
  const holding =
    (row: Readonly<Record<string, unknown>>) =>
    (sql: string): string =>
      isItemsLoad(sql) ? JSON.stringify([row]) : isUpdate(sql) ? JSON.stringify([{ id: row.id }]) : unasked(sql)

  // A ticket nothing captures is in the ledger only if this records it, in
  // the session Claude is working in, as Claude's word and not the tracker's.
  test('a new ticket is tracked in this session', async ($, on) => {
    const calls = world(on, tracking)
    await start($)

    const url = 'https://jira.test/PROJ-41'
    expect((await callTicket($, { tracker: 'Jira', id: 'PROJ-41', title: 'Fix login', url, status: 'To Do' })).result).toBe(`Tracking jira PROJ-41. ${NOWHERE}`)
    const script = calls.sql.find(isInsert)
    expect(script).toContain('"session":"S-0001","tracker":"jira","id":"PROJ-41","title":"Fix login","status":"To Do","isOpen":true')
    expect(script).toContain(`"url":"${url}"`)
    expect(script).toContain('"actor":"agent"')
    expect(calls.bd).toEqual([])

    await callTicket($, { tracker: 'jira', id: 'PROJ-42', title: 'Done already', is_open: false })
    expect(calls.sql.filter(isInsert).at(-1)).toContain('"id":"PROJ-42","title":"Done already","status":"","isOpen":false')
  })

  // Asked to add a ticket to a topic, Claude can tell the person whether it
  // did only if it is told.
  test('the answer says which topic a ticket went to, or is in', async ($, on) => {
    const [first] = JSON.parse(UNASKED) as object[]
    const topics = '[{"project":"/work/repo","id":"T-0001","name":"Parser","archived_at":null,"created_at":"x","updated_at":"x"}]'
    const sessions = JSON.stringify([{ ...first, topic: 'T-0001' }, { ...first, id: 'S-0002', name: 'Oct 26' }])
    let held = tracking
    world(on, sql => (sql.includes('FROM topics\nORDER BY') ? topics : sql.includes('FROM sessions\nORDER BY') ? sessions : held(sql)))
    await start($)
    const given = { tracker: 'jira', id: 'PROJ-41', title: 'Fix login' }
    expect((await callTicket($, given)).result).toBe('Tracking jira PROJ-41. It is in this session, in the topic "Parser".')
    held = holding({ ...ticketRow('jira', 'PROJ-41'), ledger_session: 'S-0002' })
    expect((await callTicket($, given)).result).toBe(
      'Updated jira PROJ-41. It is in the ledger session S-0002 "Oct 26", in no topic; the person can move it from the pane.',
    )
  })

  // Where it is comes from what is read after; unread, it is not guessed.
  test('the answer names no place when the ledger cannot be read again', async ($, on) => {
    let isWritten = false
    world(on, sql => {
      if (isWritten && isItemsLoad(sql)) return null
      isWritten ||= isInsert(sql)
      return tracking(sql)
    })
    await start($)
    expect((await callTicket($, { tracker: 'jira', id: 'PROJ-41', title: 'Fix login' })).result).toBe('Tracking jira PROJ-41.')
  })

  // A row with no title could not be told from another; and a call that
  // changes nothing must not read as one that did.
  test('a call that lacks what it needs is refused', async ($, on) => {
    let held = unasked
    const calls = world(on, sql => held(sql))
    await start($)

    const untitled = 'title is needed: jira PROJ-41 is not tracked yet.'
    expect((await callTicket($, { tracker: 'jira', id: 'PROJ-41' })).deny).toBe(untitled)
    expect((await callTicket($, { tracker: 'jira', id: 'PROJ-41', status: 'Done' })).deny).toBe(untitled)
    expect((await callTicket($, { tracker: 'jira', id: '-rf', title: 'x' })).deny).toBe('id must not start with "-" or contain spaces.')
    held = holding(ticketRow('jira', 'PROJ-41'))
    expect((await callTicket($, { tracker: 'jira', id: 'PROJ-41' })).deny).toBe('Nothing to update: give a title, url, status or is_open.')
    expect(calls.sql.some(isInsert)).toBe(false)
  })

  // Only what is given may reach the store: a title left out must not blank
  // the one there, nor a status alone say the ticket is open.
  test('a tracked ticket is updated with the fields given', async ($, on) => {
    const calls = world(on, holding(ticketRow('jira', 'PROJ-41')))
    await start($)

    expect((await callTicket($, { tracker: 'jira', id: 'PROJ-41', status: 'Done', is_open: false })).result).toBe('Updated jira PROJ-41.')
    const script = calls.sql.find(isUpdate)
    expect(script).toContain('"tracker":"jira","id":"PROJ-41","title":null,"url":null,"status":"Done","isOpen":false')
    expect(script).toContain('"actor":"agent"')
    expect(calls.sql.some(isInsert)).toBe(false)
  })

  // bd is the authority on its own beads: what it says is kept, whatever
  // Claude believed, and only the link, which bd does not hold, is Claude's.
  test('a bead takes its title and status from bd', async ($, on) => {
    const calls = world(on, tracking, () => '[{"id":"ws-a","title":"From bd","status":"closed"}]')
    await start($)

    const given = { tracker: 'bd', id: 'ws-a', title: 'Made up', status: 'open', is_open: true, url: 'https://x.test/a' }
    expect((await callTicket($, given)).result).toBe(`Tracking ws-a. ${NOWHERE}`)
    const script = calls.sql.find(isInsert)
    expect(script).toContain('"id":"ws-a","title":"From bd","status":"closed"')
    expect(script).toContain('"isOpen":false')
    expect(script).toContain('"url":"https://x.test/a"')
    expect((await callTicket($, { tracker: 'bd', id: 'ws-a' })).result).toBe(`Tracking ws-a. ${NOWHERE}`)
  })

  // A parallel session may track the ticket between the look and the write.
  // What Claude gave must then change the one there, not be dropped under
  // an answer that says it was recorded.
  test('a ticket another session tracked meanwhile is updated', async ($, on) => {
    let isThere = false
    const calls = world(on, sql => {
      if (isInsert(sql)) {
        isThere = true
        return '[{"tracked":0}]'
      }
      return isUpdate(sql) && isThere ? '[{"id":"PROJ-41"}]' : unasked(sql)
    })
    await start($)

    const answer = await callTicket($, { tracker: 'jira', id: 'PROJ-41', title: 'Fix login', status: 'Done', is_open: false })
    expect(answer.result).toBe('Updated jira PROJ-41.')
    expect(calls.sql.filter(isUpdate).at(-1)).toContain('"title":"Fix login","url":null,"status":"Done","isOpen":false')
    expect(calls.sql.findLastIndex(isUpdate)).toBeGreaterThan(calls.sql.findIndex(isInsert))
  })

  // The same for a bead, whose link is all that is Claude's to give.
  test('a bead another session tracked meanwhile keeps the link given', async ($, on) => {
    const calls = world(
      on,
      sql => (isInsert(sql) ? '[{"tracked":0}]' : isUpdate(sql) ? '[{"id":"ws-a"}]' : unasked(sql)),
      () => '[{"id":"ws-a","title":"From bd","status":"open"}]',
    )
    await start($)

    expect((await callTicket($, { tracker: 'bd', id: 'ws-a', url: 'https://x.test/a' })).result).toBe('Updated ws-a.')
    expect(calls.sql.find(isUpdate)).toContain('"url":"https://x.test/a"')
  })

  // Already tracked, a bead is refreshed from bd, and its link kept; with
  // nothing given there is still bd's word to take.
  test('a tracked bead is refreshed from bd', async ($, on) => {
    const calls = world(on, holding(ticketRow('bd', 'ws-a')), () => '[{"id":"ws-a","title":"From bd","status":"blocked"}]')
    await start($)

    expect((await callTicket($, { tracker: 'bd', id: 'ws-a', title: 'Made up', url: 'https://x.test/a' })).result).toBe('Updated ws-a.')
    expect(calls.sql.some(sql => sql.includes('"title":"From bd","status":"blocked","isOpen":true'))).toBe(true)
    expect(calls.sql.find(isUpdate)).toContain('"title":null,"url":"https://x.test/a","status":null,"isOpen":null')
    expect((await callTicket($, { tracker: 'bd', id: 'ws-a' })).result).toBe('Updated ws-a.')
    expect(calls.sql.filter(isUpdate)).toHaveLength(1)
    expect(calls.sql.some(sql => sql.includes('Made up'))).toBe(false)
  })

  // A bead that does not exist, or that bd could not be asked about, must
  // not be tracked on Claude's word.
  test('a bead bd does not vouch for is refused', async ($, on) => {
    let answer = '[]'
    const calls = world(on, unasked, () => answer)
    await start($)

    expect((await callTicket($, { tracker: 'bd', id: 'ws-zz', title: 'x' })).deny).toBe('bd has no bead ws-zz.')
    answer = 'Error: timed out'
    expect((await callTicket($, { tracker: 'bd', id: 'ws-zz', title: 'x' })).deny).toBe('bd did not answer: bd list exited 0 without a list.')
    expect(calls.sql.some(isInsert)).toBe(false)
  })

  // Claude must not go on believing the ticket is on record.
  test('a write the database refuses is reported', async ($, on) => {
    world(on, sql => (isInsert(sql) ? null : unasked(sql)))
    await start($)

    expect((await callTicket($, { tracker: 'jira', id: 'PROJ-41', title: 'x' })).deny).toMatch(/^The ledger could not record that: .*disk I\/O error/)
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
        ? '[{"settled":1,"status":"resolved","resolution":"b"}]'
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

  // Another session settled it first: Claude must learn the answer that
  // stands rather than believe its own was taken, in either project.
  test('a decision settled already is refused with how it was settled', async ($, on) => {
    world(on, sql =>
      sql.includes('UPDATE items SET') ? '[{"settled":0,"status":"resolved","resolution":"SQLite"}]' : projects(sql),
    )
    await start($)

    const refusal = 'D-AAAA is already resolved: SQLite. Only the person can reopen it, with o in the pane.'
    expect((await callLedger($, { action: 'resolve', id: 'D-AAAA', resolution: 'JSON' })).deny).toBe(refusal)
    expect((await callLedger($, { action: 'drop', id: 'D-AAAA', project: 'other' })).deny).toBe(refusal)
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
      sql.includes('SELECT item_id') ? '[{"tracker":"","item_id":"D-AAAA","title":"Which store?","action":"resolved","detail":"SQLite"}]' : '',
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

  // `claude --bg` starts one as if a person were at it, and it would wait for
  // an answer that nobody gives.
  test('a session in the background is not asked, nor taken for one that was', async ($, on) => {
    const env = { CLAUDE_JOB_DIR: '/home/pat/.claude/jobs/3f0c12ab' }
    const calls = world(on, unasked, undefined, undefined, undefined, { files: {}, env })
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)

    const entered = await $.prompt.submit({ text: 'Update the parser', wait: false, origin: { kind: 'composer' } })
    const context = 'drop' in entered ? [] : (entered.context ?? [])
    expect(context.some(text => text.includes('Which ledger topic should this session belong to?'))).toBe(false)
    expect(calls.sql.some(sql => sql.includes('topic_asked_at = COALESCE'))).toBe(false)
    expect(calls.sql.find(sql => sql.includes('SET first_prompt'))).toMatch(/"prompt":"Update the parser"/)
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

  // The shell may be in a worktree that a command just removed.
  test('the ledger is kept when the folder the shell is in was deleted', async ($, on) => {
    const asked: string[] = []
    const calls = world(on, unasked, () => '', undefined, undefined, {
      files: {},
      cwd: () => '/work/gone',
      git: folder => {
        asked.push(folder)
        return `${folder}\n${folder}/.git\n`
      },
      isFolderGone: true,
    })
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)
    await $.prompt.submit({ text: 'First', wait: false, origin: { kind: 'composer' } })
    expect(registered(calls, ROOT)).toBe(true)
    expect(asked).toContain(ROOT)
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

  // A shell left in a repository inside the project, as by a `cd` before the
  // plugin is reloaded, does not make that repository the session's project.
  test('a shell in a nested repository does not move the session there', async ($, on) => {
    const nested = `${ROOT}/internal`
    const calls = world(on, unasked, undefined, undefined, undefined, {
      files: {},
      cwd: () => nested,
      git: folder => (folder === ROOT ? `${ROOT}\n${ROOT}/.git\n` : null),
    })
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)
    await $.prompt.submit({ text: 'First', wait: false, origin: { kind: 'composer' } })
    expect(registered(calls, ROOT)).toBe(true)
    expect(registered(calls, nested)).toBe(false)
  })

  // The host names the main working tree for a linked one, so this must too,
  // or one project would be two in the ledger.
  test('a linked working tree is its repository’s project, wherever the shell is', async ($, on) => {
    const calls = world(on, unasked, undefined, () => '/work/tree', undefined, {
      files: {},
      cwd: () => '/work/tree/src/nested',
      git: () => `/work/tree\n${ROOT}/.git/worktrees/tree\n`,
    })
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)
    await $.prompt.submit({ text: 'First', wait: false, origin: { kind: 'composer' } })
    expect(registered(calls, ROOT)).toBe(true)
    expect(registered(calls, '/work/tree')).toBe(false)
  })

  test('a root outside any repository is a project of its own', async ($, on) => {
    const calls = world(on, unasked, undefined, () => '/home/pat/notes', undefined, { files: {}, cwd: () => ROOT })
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)
    await $.prompt.submit({ text: 'First', wait: false, origin: { kind: 'composer' } })
    expect(registered(calls, '/home/pat/notes')).toBe(true)
    expect(registered(calls, ROOT)).toBe(false)
  })

  // Claude Code may carry a conversation on in another process under a new
  // ID; to the person it is the same session, already in its topic.
  const FORKED = '{"type":"derived-from","v":1,"sessionId":"s1","sessions":[{"type":"claude_code_session","id":"s0","via":"fork"}]}\n'
  const newLink = (calls: Calls): string => calls.sql.find(sql => sql.includes('INSERT INTO session_links')) ?? ''

  test('a conversation that goes on under a new ID stays in its topic', async ($, on) => {
    const calls = world(
      on,
      sql => (sql.includes('AS carried') ? '[{"carried":1,"topic":"T-0001","asked":"2026-12-21T12:00:00.000Z"}]' : unasked(sql)),
      undefined, undefined, undefined, { files: {}, forkedFrom: FORKED },
    )
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)
    await $.prompt.submit({ text: 'Go on', wait: false, origin: { kind: 'composer' } })
    expect(calls.sql.find(sql => sql.includes('AS carried'))).toMatch(/"s0"/)
    expect(newLink(calls)).toMatch(/"topic":"T-0001"/)
    expect(newLink(calls)).toMatch(/"topicAskedAt":"2026-12-21T12:00:00.000Z"/)
    expect(calls.searched).toEqual(['/home/pat/.claude/projects'])
  })

  // Claude Code keeps its transcripts where this variable says, when set.
  test('transcripts are looked for in the folder Claude Code uses', async ($, on) => {
    const calls = world(on, unasked, undefined, undefined, undefined, { files: {}, env: { CLAUDE_CONFIG_DIR: '/home/pat/other' } })
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)
    await $.prompt.submit({ text: 'Hello', wait: false, origin: { kind: 'composer' } })
    expect(calls.searched).toEqual(['/home/pat/other/projects'])
  })

  /** A database that links each Claude Code session to a ledger session of its own, `S-` and its ID. */
  const linking = (sql: string): string => {
    const id = /"claudeSession":"(s\d)"/.exec(sql)?.[1]
    return sql.includes('SELECT ledger_session FROM session_links') ? `[{"ledger_session":"S-${id}"}]` : ''
  }
  /** The ledger session a decision was written to. */
  const writtenTo = (calls: Calls, title: string): string | undefined =>
    /"ledgerSession":"([^"]+)"/.exec(calls.sql.find(sql => sql.includes('INSERT INTO items') && sql.includes(title)) ?? '')?.[1]

  // After a `/clear` the first use looks up where the session belongs, and
  // what is recorded meanwhile is the new conversation's too.
  test('what is recorded while a session is being linked is that session’s', async ($, on) => {
    const clock = mock.clock(on)
    let id = 's1'
    let release = (_line: string): void => undefined
    const held = new Promise<string>(resolve => (release = resolve))
    const calls = world(on, linking, undefined, undefined, undefined, { files: {}, id: () => id, forkedFrom: () => (id === 's1' ? Promise.resolve('') : held) })
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)
    await $.prompt.submit({ text: 'First', wait: false, origin: { kind: 'composer' } })
    id = 's2'
    const first = $.prompt.submit({ text: 'Second', wait: false, origin: { kind: 'composer' } })
    // Each use goes as far as it can while the lookup is held.
    await clock.settle()
    const second = callLedger($, { action: 'open', title: 'Meanwhile' })
    await clock.settle()
    release('')
    await Promise.all([first, second])
    expect(writtenTo(calls, 'Meanwhile')).toBe('S-s2')
  })

  // One failure must not leave the rest of the conversation in the last one's.
  test('a session that could not be linked is linked at its next use', async ($, on) => {
    let id = 's1'
    let isFailing = false
    const calls = world(on, sql => (isFailing ? null : linking(sql)), undefined, undefined, undefined, { files: {}, id: () => id })
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)
    await $.prompt.submit({ text: 'First', wait: false, origin: { kind: 'composer' } })
    id = 's2'
    isFailing = true
    await $.prompt.submit({ text: 'Second', wait: false, origin: { kind: 'composer' } })
    expect((await callLedger($, { action: 'open', title: 'Lost' })).deny).toBeDefined()
    isFailing = false
    await callLedger($, { action: 'open', title: 'Afterward' })
    expect(writtenTo(calls, 'Afterward')).toBe('S-s2')
  })

  // An IDE such as Zed starts a chat as a script would, with no one at a
  // prompt and nothing attached, yet a person is at it: it is asked, once. A
  // real script has no one to answer, and must not get the question in its
  // output.
  const ADAPTER = { CLAUDE_CODE_ENTRYPOINT: 'sdk-ts', CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS: '1' }
  for (const [what, env, isAsked] of [
    ['a chat in an IDE is asked', ADAPTER, true],
    ['a claude -p run is not asked', { ...ADAPTER, CLAUDE_CODE_ENTRYPOINT: 'sdk-cli' }, false],
    ['another SDK program is not asked', { CLAUDE_CODE_ENTRYPOINT: 'sdk-ts' }, false],
    // It inherits what the adapter set for the chat it is run from.
    ['a claude -p run from an IDE chat’s own shell is not asked', { ...ADAPTER, CLAUDE_CODE_CHILD_SESSION: '1' }, false],
  ] as const) {
    test(what, async ($, on) => {
      let hasBeenAsked = false
      const sqlite = (sql: string): string => {
        if (sql.includes('topic_asked_at = COALESCE')) hasBeenAsked = true
        const answer = unasked(sql)
        return hasBeenAsked ? answer.replace('"topic_asked_at":null', '"topic_asked_at":"2026-10-25T12:00:00.000Z"') : answer
      }
      world(on, sqlite, undefined, undefined, undefined, { files: {}, env })
      on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
      await $.session.start({ cwd: ROOT, surface: null, isInteractive: false })
      const isQuestionSent = async (text: string): Promise<boolean> => {
        const entered = await $.prompt.submit({ text, wait: false, origin: { kind: 'sdk' } })
        return ('drop' in entered ? [] : (entered.context ?? [])).some(one => one.includes('Which ledger topic'))
      }
      expect(await isQuestionSent('Fix the parser')).toBe(isAsked)
      expect(await isQuestionSent('Go on')).toBe(false)
    })
  }

  // Without that line there is nothing to go by, and the question is put.
  for (const [what, forkedFrom] of [
    ['no line', undefined],
    ['no JSON', 'not JSON\n'],
    ['another form', '{"type":"derived-from","sessions":"?"}\n'],
  ] as const) {
    test(`a session whose transcript has ${what} on its past starts in no topic`, async ($, on) => {
      const calls = world(on, unasked, undefined, undefined, undefined, { files: {}, ...(forkedFrom === undefined ? {} : { forkedFrom }) })
      on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
      await start($)
      const entered = await $.prompt.submit({ text: 'Hello', wait: false, origin: { kind: 'composer' } })
      expect(newLink(calls)).toMatch(/"topic":null/)
      expect(calls.sql.some(sql => sql.includes('AS carried'))).toBe(false)
      expect(('drop' in entered ? [] : (entered.context ?? [])).some(text => text.includes('Which ledger topic'))).toBe(true)
    })
  }

  // Looked for once: a reload, or a resumed session, finds its own link.
  test('a session the ledger knows is not looked up', async ($, on) => {
    const calls = world(on, sql => (sql.includes('AS linked') ? '[{"linked":1}]' : unasked(sql)), undefined, undefined, undefined, { files: {}, forkedFrom: FORKED })
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)
    await $.prompt.submit({ text: 'Hello', wait: false, origin: { kind: 'composer' } })
    expect(calls.sql.some(sql => sql.includes('AS carried'))).toBe(false)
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
    expect(calls.sql.some(sql => sql.includes("'ticket'") && sql.includes('probe-1z1'))).toBe(true)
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
      '[{"project":"/work/repo","id":"probe-1z1","ledger_session":"S-0001","kind":"ticket","tracker":"bd","url":null,"reported_at":"2026-10-25T12:00:00.000Z","checked_at":null,"title":"First probe",' +
      '"status":"open","options":"[]","resolution":null,"source":"shell","promoted_to":null,"session_id":"s1",' +
      '"created_at":"2026-10-25T12:00:00.000Z","updated_at":"2026-10-25T12:00:00.000Z","settled_at":null}]'
    const calls = world(
      on,
      sql => (sql.includes('FROM items\nWHERE kind IN') ? bead : unasked(sql)),
      argv => (argv[1] === 'show' && argv[2] === 'probe-1z1' ? 'probe-1z1 · First probe   [P2 · OPEN]   \n\nDESCRIPTION\n' : '[]'),
    )
    await start($)

    const ui = await openPane($)
    const row = JSON.stringify({ row: 'item', project: ROOT, tracker: 'bd', id: 'probe-1z1' })
    await ui.press({ key: row })
    await ui.press({ key: row })
    expect(calls.bd.at(-1)).toEqual({ argv: ['bd', 'show', 'probe-1z1'], cwd: ROOT })
    expect((await ui.find({ type: 'Text', text: /DESCRIPTION/ }))?.text).toBe('      DESCRIPTION')
    await ui.press({ key: row })
    expect(await ui.find({ type: 'Text', text: /DESCRIPTION/ })).toBeUndefined()
    await ui.unmount()
  })

  // Nothing can tell the ledger a ticket is done where its tracker cannot be
  // asked, so the person can, and Claude hears of it with the next prompt.
  test('r marks another tracker’s ticket done, and o reopens it', async ($, on) => {
    let row: Readonly<Record<string, unknown>> = ticketRow('jira', 'PROJ-41')
    let notes = ''
    const calls = world(on, sql => {
      if (isItemsLoad(sql)) return JSON.stringify([row])
      if (sql.includes('SELECT item_id')) return notes
      if (!sql.includes('"actor":"person"') || !sql.includes('RETURNING id')) return unasked(sql)
      const isOpen = sql.includes('"isOpen":true')
      row = { ...row, settled_at: isOpen ? null : '2026-12-22T12:00:00.000Z' }
      notes = JSON.stringify([
        { tracker: 'jira', item_id: 'PROJ-41', title: 'Fix login', action: isOpen ? 'reopened' : 'resolved', detail: null },
      ])
      return '[{"id":"PROJ-41"}]'
    })
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)

    const ui = await openPane($)
    const key = JSON.stringify({ row: 'item', project: ROOT, tracker: 'jira', id: 'PROJ-41' })
    expect((await ui.find({ key }))?.text).toMatch(/● jira PROJ-41 Fix login \[In Progress, as of Dec 21\]/)
    await ui.press({ key })
    expect((await ui.find({ key: 'done' }))?.props.hotkey).toBe('r')
    expect(await ui.find({ key: 'reopen' })).toBeUndefined()
    await ui.press({ key: 'done' })
    expect(calls.sql.find(sql => sql.includes('"isOpen":false'))).toMatch(/"tracker":"jira","id":"PROJ-41".*"actor":"person"/)

    const entered = await $.prompt.submit({ text: 'carry on', wait: false, origin: { kind: 'composer' } })
    expect('drop' in entered ? [] : entered.context).toContain(
      'Since your last turn, the person changed the decision ledger:\n- marked jira PROJ-41 (Fix login) as done',
    )
    await ui.press({ key: 'show done' })
    expect(await ui.find({ key: 'done' })).toBeUndefined()
    expect((await ui.find({ key: 'reopen' }))?.props.hotkey).toBe('o')
    await ui.press({ key: 'reopen' })
    expect(calls.sql.some(sql => sql.includes('"isOpen":true') && sql.includes('"actor":"person"'))).toBe(true)
    await ui.unmount()
  })

  // bd says whether a bead is closed; a key that said otherwise would be
  // undone by the next refresh.
  test('a bead offers neither done nor reopen', async ($, on) => {
    const rows = [ticketRow('bd', 'ws-a'), ticketRow('bd', 'ws-b', { status: 'closed', settled_at: '2026-12-21T12:00:00.000Z' })]
    world(on, sql => (isItemsLoad(sql) ? JSON.stringify(rows) : unasked(sql)))
    await start($)

    const ui = await openPane($)
    await ui.press({ key: 'show done' })
    for (const id of ['ws-a', 'ws-b']) {
      await ui.press({ key: JSON.stringify({ row: 'item', project: ROOT, tracker: 'bd', id }) })
      expect(await ui.find({ key: 'done' })).toBeUndefined()
      expect(await ui.find({ key: 'reopen' })).toBeUndefined()
    }
    await ui.unmount()
  })

  // With no tracker to ask, the detail is what the ledger holds, at once,
  // and bd is not asked about a ticket that is not its own.
  test('another tracker’s ticket expands to what the ledger holds', async ($, on) => {
    const row = ticketRow('jira', 'PROJ-41', { url: 'https://jira.test/PROJ-41' })
    const calls = world(on, sql => (isItemsLoad(sql) ? JSON.stringify([row]) : unasked(sql)))
    await start($)

    const ui = await openPane($)
    const key = JSON.stringify({ row: 'item', project: ROOT, tracker: 'jira', id: 'PROJ-41' })
    await ui.press({ key })
    await ui.press({ key })
    expect(await ui.find({ type: 'Text', text: '      https://jira.test/PROJ-41' })).toBeDefined()
    expect(await ui.find({ type: 'Text', text: '      In Progress, as of Dec 21' })).toBeDefined()
    expect(calls.bd).toEqual([])
    await ui.unmount()
  })

  // Beads and other tickets are counted together, so the words must cover both.
  test('the counts and the untracking help speak of tickets', async ($, on) => {
    const rows = [ticketRow('jira', 'PROJ-41'), ticketRow('bd', 'ws-a')]
    world(on, sql => (isItemsLoad(sql) ? JSON.stringify(rows) : unasked(sql)))
    await start($)

    const ui = await openPane($)
    expect(await ui.find({ type: 'Text', text: /0 open decisions · 2 tickets/ })).toBeDefined()
    await ui.press({ key: JSON.stringify({ row: 'item', project: ROOT, tracker: 'jira', id: 'PROJ-41' }) })
    await ui.press({ key: 'help' })
    expect((await ui.find({ key: 'help-d' }))?.text).toBe(
      'd untrack: stops listing this ticket in the ledger; tickets in their trackers are untouched',
    )
    await ui.unmount()
  })

  // Two trackers may each have an X-1: selecting, expanding and untracking
  // one must leave the other's row as it was.
  test('tickets sharing an ID are selected and acted on apart', async ($, on) => {
    const row = (tracker: string) =>
      `{"project":"/work/repo","tracker":"${tracker}","id":"X-1","ledger_session":"S-0001","kind":"ticket","title":"In ${tracker}",` +
      '"status":"open","url":null,"options":"[]","resolution":null,"source":"shell","promoted_to":null,"session_id":"s1",' +
      '"created_at":"2026-10-25T12:00:00.000Z","updated_at":"2026-10-25T12:00:00.000Z","settled_at":null,' +
      '"reported_at":"2026-10-25T12:00:00.000Z","checked_at":null}'
    const calls = world(
      on,
      sql => (sql.includes('FROM items\nWHERE kind IN') ? `[${row('jira')},${row('bd')}]` : unasked(sql)),
      argv => (argv[1] === 'show' ? 'DESCRIPTION\n' : '[]'),
    )
    await start($)

    const ui = await openPane($)
    const key = (tracker: string) => JSON.stringify({ row: 'item', project: ROOT, tracker, id: 'X-1' })
    await ui.press({ key: key('bd') })
    expect((await ui.find({ key: key('bd') }))?.text).toMatch(/^▸/)
    expect((await ui.find({ key: key('jira') }))?.text).toMatch(/^ /)
    await ui.press({ key: key('bd') })
    expect(await ui.find({ key: `${key('bd')}+detail` })).toBeDefined()
    expect(await ui.find({ key: `${key('jira')}+detail` })).toBeUndefined()
    await ui.press({ key: 'untrack' })
    expect(calls.sql.find(sql => sql.includes('"action":"untracked"'))).toMatch(/"tracker":"bd","id":"X-1"/)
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
    expect(await ui.find({ type: 'Text', text: 'ledger-pane 1.2.3' })).toBeDefined()
    expect((await ui.find({ key: 'help-u' }))?.text).toBe('u up: goes up one tier')
    expect((await ui.find({ key: 'help-n' }))?.text).toMatch(/^n ask the agent: /)
    await ui.press({ key: 'up' })
    expect((await ui.find({ key: 'help-n' }))?.text).toMatch(/^n new topic: makes a topic in this project/)
    await ui.press({ key: 'hide help' })
    expect(await ui.find({ key: 'help-u' })).toBeUndefined()
    await ui.unmount()
  })

  // The keys follow the tier: topics are made in a project, and sessions
  // are filed where they are listed or shown.
  test('a topic is made only in a project, and t shows only on a session', async ($, on) => {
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
      '[{"project":"/work/repo","id":"D-AAAA","ledger_session":"S-0002","kind":"decision","tracker":"","title":"Old",' +
      '"status":"open","options":"[]","resolution":null,"source":"tool","promoted_to":null,"session_id":"old",' +
      '"created_at":"2026-10-22T12:00:00.000Z","updated_at":"2026-10-22T12:00:00.000Z","settled_at":null}]'
    const calls = world(on, sql =>
      sql.includes('FROM sessions\nORDER BY')
        ? JSON.stringify([...JSON.parse(UNASKED), ...JSON.parse(earlier)])
        : sql.includes('FROM items\nWHERE kind IN')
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
      '[{"project":"/work/repo","id":"D-AAAA","ledger_session":"S-0002","kind":"decision","tracker":"","title":"Old",' +
      '"status":"open","options":"[]","resolution":null,"source":"tool","promoted_to":null,"session_id":"old",' +
      '"created_at":"2026-10-22T12:00:00.000Z","updated_at":"2026-10-22T12:00:00.000Z","settled_at":null}]'
    const topics =
      '[{"project":"/work/repo","id":"T-0001","name":"Parser","archived_at":null,' +
      '"created_at":"2026-10-25T12:00:00.000Z","updated_at":"2026-10-25T12:00:00.000Z"}]'
    const ledger = (sql: string): string =>
      sql.includes('FROM sessions\nORDER BY')
        ? JSON.stringify([...JSON.parse(UNASKED), ...JSON.parse(earlier)])
        : sql.includes('FROM items\nWHERE kind IN')
          ? item
          : sql.includes('FROM topics\nORDER BY')
            ? topics
            : ''
    const itemRow = JSON.stringify({ row: 'item', project: ROOT, tracker: '', id: 'D-AAAA' })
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

    // The host keeps the ring's place by number: moved before the row's own
    // keys are drawn above it, it would end up on one of those.
    test('drawn before the ring moves onto the row', async ($, on) => {
      const pane: PaneSurface = { isUp: false, painted: [] }
      world(on, ledger, undefined, undefined, pane)
      await start($)
      const ui = await openPane($)
      let isDrawn: boolean | null = null
      pane.focusing = async () => {
        isDrawn = (await ui.find({ key: 'move' })) !== undefined
      }
      await $.ui.focus({ component: 'Pane', requestId: 'ledger', element: itemRow, origin: { kind: 'person' } } as unknown as Parameters<
        Engine['ui']['focus']
      >[0])
      expect(isDrawn).toBe(true)
      await ui.unmount()
    })

    // A busy computer draws late, and the ring is then left on a key.
    test('the ring is put on the row again, unless the person moved on', async ($, on) => {
      const clock = mock.clock(on)
      const pane: PaneSurface = { isUp: false, painted: [] }
      world(on, ledger, undefined, undefined, pane)
      await start($)
      const ui = await openPane($)
      let moves = 0
      pane.focusing = async () => void (moves += 1)
      const tab = (element: string) =>
        $.ui.focus({ component: 'Pane', requestId: 'ledger', element, origin: { kind: 'person' } } as unknown as Parameters<Engine['ui']['focus']>[0])
      const landed = tab(itemRow)
      await clock.advance(1_000)
      await landed
      await clock.advance(1_000)
      await clock.settle()
      expect(moves).toBe(2)
      // Onto another row, and off it before the ring is looked at again.
      const again = tab(JSON.stringify({ row: 'session', project: ROOT, session: 'S-0002' }))
      await clock.advance(100)
      await again
      await tab('help')
      await clock.advance(1_000)
      await clock.settle()
      expect(moves).toBe(4)
      await ui.unmount()
    })

    // What is typed after r would go to Claude's prompt: a field takes the
    // keyboard by itself only while the ring has never been moved.
    test('a field that opens gets the ring', async ($, on) => {
      const clock = mock.clock(on)
      const pane: PaneSurface = { isUp: false, painted: [] }
      world(on, ledger, undefined, undefined, pane)
      await start($)
      const ui = await openPane($)
      const onto: (string | undefined)[] = []
      pane.focusing = async element => void onto.push(element)
      const press = async (key: string) => {
        await ui.press({ key })
        await clock.advance(100)
        await clock.settle()
      }
      await press(itemRow)
      await press('resolve')
      await press(JSON.stringify({ row: 'session', project: ROOT, session: 'S-0002' }))
      await press('rename')
      expect(onto.filter(one => one === 'resolution' || one === 'naming')).toEqual(['resolution', 'naming'])
      await ui.unmount()
    })

    // Keys typed into a field act on the pane when the ring is not in it, and d
    // drops a decision without asking.
    test('a row the ring was on its way to does not take it from a field', async ($, on) => {
      const clock = mock.clock(on)
      const pane: PaneSurface = { isUp: false, painted: [] }
      world(on, ledger, undefined, undefined, pane)
      await start($)
      const ui = await openPane($)
      await ui.press({ key: itemRow })
      const onto: (string | undefined)[] = []
      pane.focusing = async element => void onto.push(element)
      const late = $.ui.focus({
        component: 'Pane',
        requestId: 'ledger',
        element: JSON.stringify({ row: 'session', project: ROOT, session: 'S-0002' }),
        origin: { kind: 'person' },
      } as unknown as Parameters<Engine['ui']['focus']>[0])
      await clock.advance(10)
      await ui.press({ key: 'rename' })
      await clock.advance(1_000)
      await late
      await clock.advance(1_000)
      await clock.settle()
      expect(onto).toEqual(['naming'])
      await ui.unmount()
    })

    // With no topic there is no digit to press: a name is all there is to give.
    for (const [name, held, expected] of [
      ['the field for a first topic gets the ring', (sql: string) => (sql.includes('FROM topics\nORDER BY') ? '' : ledger(sql)), ['pick-new']],
      ['the field for a new topic beside others does not', ledger, []],
    ] as const) {
      test(name, async ($, on) => {
        const clock = mock.clock(on)
        const pane: PaneSurface = { isUp: false, painted: [] }
        world(on, held, undefined, undefined, pane)
        await start($)
        const ui = await openPane($)
        await ui.press({ key: JSON.stringify({ row: 'session', project: ROOT, session: 'S-0002' }) })
        const onto: (string | undefined)[] = []
        pane.focusing = async element => void onto.push(element)
        await ui.press({ key: 'add to topic' })
        await clock.advance(100)
        await clock.settle()
        expect(onto).toEqual([...expected])
        await ui.unmount()
      })
    }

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
    expect((await ui.find({ type: 'Text', text: /^Clear session/ }))?.text).toMatch(/Tickets in their trackers are untouched/)
    const before = calls.bd.length
    await ui.press({ key: 'confirm-clear' })
    expect(calls.sql.some(sql => sql.includes('DELETE FROM session_links') && sql.includes('"action":"cleared"'))).toBe(true)
    expect(calls.bd.length).toBe(before)
    await ui.unmount()
  })

  // The session shown is this one's own: what is recorded after it is gone
  // must go to a new one, though making that failed the first time.
  test('after its own session is cleared, a decision goes to a new one', async ($, on) => {
    let isCleared = false
    let isFailing = false
    const calls = world(on, sql => {
      if (sql.includes('"action":"cleared"')) {
        isCleared = isFailing = true
        return ''
      }
      if (isFailing) return null
      return isCleared && sql.includes('SELECT ledger_session FROM session_links') ? '[{"ledger_session":"S-0002"}]' : unasked(sql)
    })
    await start($)
    const ui = await openPane($)
    await ui.press({ key: JSON.stringify({ row: 'session', project: ROOT, session: 'S-0001' }) })
    await ui.press({ key: 'clear' })
    await ui.press({ key: 'confirm-clear' })
    expect(isCleared).toBe(true)
    isFailing = false
    await callLedger($, { action: 'open', title: 'After the clear' })
    const written = calls.sql.find(sql => sql.includes('INSERT INTO items') && sql.includes('After the clear'))
    expect(written).toMatch(/"ledgerSession":"S-0002"/)
    await ui.unmount()
  })

  // A settled item can be cleared on its own, asked first, and never by
  // running bd; an outstanding one has no k, since d lets it go.
  test('k clears one settled item, asked first', async ($, on) => {
    const row = (id: string, status: string, settled: string | null) =>
      `{"project":"/work/repo","id":"${id}","ledger_session":"S-0001","kind":"ticket","tracker":"bd","url":null,"reported_at":"2026-10-25T12:00:00.000Z","checked_at":null,"title":"Bead ${id}",` +
      `"status":"${status}","options":"[]","resolution":null,"source":"shell","promoted_to":null,"session_id":"s1",` +
      `"created_at":"2026-10-25T12:00:00.000Z","updated_at":"2026-10-25T12:00:00.000Z","settled_at":${settled === null ? 'null' : `"${settled}"`}}`
    const items = `[${row('ws-o1', 'open', null)},${row('ws-c1', 'closed', '2026-10-26T12:00:00.000Z')}]`
    const calls = world(on, sql => (sql.includes('FROM items\nWHERE kind IN') ? items : unasked(sql)))
    await start($)
    const ui = await openPane($)
    await ui.press({ key: 'show done' })

    await ui.press({ key: JSON.stringify({ row: 'item', project: ROOT, tracker: 'bd', id: 'ws-o1' }) })
    expect(await ui.find({ key: 'clear' })).toBeUndefined()

    await ui.press({ key: JSON.stringify({ row: 'item', project: ROOT, tracker: 'bd', id: 'ws-c1' }) })
    await ui.press({ key: 'clear' })
    expect((await ui.find({ type: 'Text', text: /^Clear ws-c1/ }))?.text).toMatch(/Tickets in their trackers are untouched/)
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

describe('an open pane and what others write', () => {

  /** A ticket's row as `load` reads it, titled `title`. */
  const titled = (title: string): string => `[${JSON.stringify(ticketRow('jira', 'PROJ-1', { title }))}]`

  /**
   * A ledger another session writes to: `write` gives its one ticket a new
   * title and moves the time on the file named, as SQLite does.
   */
  const shared = () => {
    const times: Record<string, number> = { 'ledger.db': 1, 'ledger.db-wal': 1 }
    let title = 'Before'
    return {
      sqlite: (sql: string): string => (isItemsLoad(sql) ? titled(title) : unasked(sql)),
      stat: (name: string) => ({ size: 4096, mtimeMs: times[name] ?? 0 }),
      write: (to: string, name = 'ledger.db') => {
        title = to
        times[name] = (times[name] ?? 0) + 1
      },
    }
  }

  /** How many times the ledger was read whole. */
  const loads = (calls: Calls): number => calls.sql.filter(isItemsLoad).length

  /** The one ticket's row in the pane. */
  const TICKET = JSON.stringify({ row: 'item', project: ROOT, tracker: 'jira', id: 'PROJ-1' })

  /** Runs /ledger, which opens the pane or closes it, without mounting a drawing. */
  const toggle = ($: Engine) =>
    $.command.run({
      command: 'ledger',
      args: '',
      origin: { kind: 'composer' },
      presentation: { isFullscreen: false, columns: 80 },
    } as Parameters<Engine['command']['run']>[0])

  // An idle session's turn never ends, so without a look of its own its pane
  // would go on showing what another session has changed. SQLite may write to
  // either file.
  for (const name of ['ledger.db', 'ledger.db-wal']) {
    test(`shows another session’s change to ${name}`, async ($, on) => {
      const clock = mock.clock(on)
      const ledger = shared()
      world(on, ledger.sqlite, undefined, undefined, { isUp: false, painted: [] }, { files: {}, stat: ledger.stat })
      await start($)
      const ui = await openPane($)
      ledger.write('After', name)
      await clock.advance(LOOK_MS)
      expect((await ui.find({ key: TICKET }))?.text).toMatch(/After/)
      await ui.unmount()
    })
  }

  // The looks go on for as long as the pane is open, so one that finds
  // nothing must not start a process.
  test('runs nothing while nothing has changed', async ($, on) => {
    const clock = mock.clock(on)
    const ledger = shared()
    const calls = world(on, ledger.sqlite, undefined, undefined, { isUp: false, painted: [] }, { files: {}, stat: ledger.stat })
    await start($)
    await toggle($)
    // The first look seeks the answers that wait.
    await clock.advance(LOOK_MS)
    const [ran, looked] = [calls.sql.length, calls.looked]
    await clock.advance(10 * LOOK_MS)
    expect(calls.sql.length).toBe(ran)
    expect(calls.looked).toBe(looked + 10)
  })

  // The pane and the answers that wait share one look, and opening the pane
  // must not leave one more running each time.
  test('looks once per interval, whether the pane is open or not and however often it was', async ($, on) => {
    const clock = mock.clock(on)
    const pane: PaneSurface = { isUp: false, painted: [] }
    const ledger = shared()
    const calls = world(on, ledger.sqlite, undefined, undefined, pane, { files: {}, stat: ledger.stat })
    await start($)
    await clock.advance(3 * LOOK_MS)
    const atStart = calls.looked
    await clock.advance(3 * LOOK_MS)
    expect(calls.looked).toBe(atStart + 3)

    await toggle($)
    pane.isUp = false
    await toggle($)
    await clock.settle()
    const reopened = calls.looked
    await clock.advance(3 * LOOK_MS)
    expect(calls.looked).toBe(reopened + 3)

  })

  // A script's session has no person to look for, and no pane once it closes.
  test('a session with no person stops looking when its pane closes', async ($, on) => {
    const clock = mock.clock(on)
    const pane: PaneSurface = { isUp: true, painted: [] }
    const calls = world(on, shared().sqlite, undefined, undefined, pane)
    await $.session.start({ cwd: ROOT, surface: 'terminal', isInteractive: false })
    await clock.advance(LOOK_MS)
    pane.isUp = false
    await clock.advance(LOOK_MS)
    const closed = [pane.asked, calls.looked]
    await clock.advance(5 * LOOK_MS)
    expect([pane.asked, calls.looked]).toEqual(closed)
  })

  // A look that found the pane closed may end after it was opened again; it
  // must end its own timer and not the one the open pane now goes by.
  test('a late look does not end the looks of a pane opened since', async ($, on) => {
    const clock = mock.clock(on)
    const pane: PaneSurface = { isUp: false, painted: [] }
    const ledger = shared()
    const calls = world(on, ledger.sqlite, undefined, undefined, pane, { files: {}, stat: ledger.stat })
    await start($)
    await toggle($)
    await clock.settle()

    let release = (): void => undefined
    pane.isUp = false
    pane.answering = () => new Promise(resolve => (release = resolve))
    await clock.advance(LOOK_MS)
    delete pane.answering
    await toggle($)
    release()
    await clock.settle()
    const reopened = calls.looked
    await clock.advance(2 * LOOK_MS)
    expect(calls.looked).toBe(reopened + 2)
  })

  // A read that failed says so, since the pane may be out of date; once one
  // succeeds it is not, and an error left there would say it still was. The
  // error of a failed write stays, as no read makes up for it, even when the
  // read after it fails too.
  test('a failed read is shown until one succeeds, a failed write after it', async ($, on) => {
    const clock = mock.clock(on)
    const ledger = shared()
    let failing: 'read' | 'write' | 'both' | null = null
    const sqlite = (sql: string): string | null => {
      if ((failing === 'read' || failing === 'both') && isItemsLoad(sql)) return null
      if (failing === 'both' && sql.includes('DELETE FROM items')) return null
      if (failing === 'write' && sql.includes('INSERT INTO items')) return null
      return ledger.sqlite(sql)
    }
    world(on, sqlite, undefined, undefined, { isUp: false, painted: [] }, { files: {}, stat: ledger.stat })
    await start($)
    const ui = await openPane($)
    const error = async () => (await ui.find({ type: 'Text', text: /Ledger error/ }))?.text

    failing = 'read'
    ledger.write('After')
    await clock.advance(LOOK_MS)
    expect(await error()).toMatch(/reading the ledger/)
    failing = null
    await clock.advance(LOOK_MS)
    expect(await error()).toBeUndefined()
    expect((await ui.find({ key: TICKET }))?.text).toMatch(/After/)

    // Nothing was written since, so only the failure calls for another read.
    failing = 'read'
    await callQuery($, {})
    expect(await error()).toMatch(/reading the ledger/)
    failing = null
    await clock.advance(LOOK_MS)
    expect(await error()).toBeUndefined()

    failing = 'both'
    await ui.press({ key: TICKET })
    await ui.press({ key: 'untrack' })
    failing = null
    await clock.advance(LOOK_MS)
    expect(await error()).toMatch(/untracking a ticket/)

    failing = 'write'
    await callLedger($, { action: 'open', title: 'Which?' })
    failing = null
    ledger.write('Later')
    await clock.advance(LOOK_MS)
    expect((await ui.find({ key: TICKET }))?.text).toMatch(/Later/)
    expect(await error()).toMatch(/recording a decision/)
    await ui.unmount()
  })

  // Reloading the plugin starts it anew under a pane that stays open, which
  // must go on being kept up to date.
  test('a plugin loaded again under an open pane looks too', async ($, on) => {
    const clock = mock.clock(on)
    const ledger = shared()
    const calls = world(on, ledger.sqlite, undefined, undefined, { isUp: true, painted: [] }, { files: {}, stat: ledger.stat })
    await start($)
    const before = loads(calls)
    ledger.write('After')
    await clock.advance(LOOK_MS)
    expect(loads(calls)).toBe(before + 1)
  })

  // What is written while the ledger is being read may be missing from what
  // was read, so the next look must read it again.
  test('a change during a read is read by the next look', async ($, on) => {
    const clock = mock.clock(on)
    const ledger = shared()
    let duringLoad = (): void => undefined
    const sqlite = (sql: string): string => {
      const answer = ledger.sqlite(sql)
      if (isItemsLoad(sql)) duringLoad()
      return answer
    }
    world(on, sqlite, undefined, undefined, { isUp: false, painted: [] }, { files: {}, stat: ledger.stat })
    await start($)
    const ui = await openPane($)
    duringLoad = () => {
      duringLoad = () => undefined
      ledger.write('Last')
    }
    ledger.write('First')
    await clock.advance(LOOK_MS)
    expect((await ui.find({ key: TICKET }))?.text).toMatch(/First/)
    await clock.advance(LOOK_MS)
    expect((await ui.find({ key: TICKET }))?.text).toMatch(/Last/)
    await ui.unmount()
  })

  // Some builds of SQLite make an empty -wal file for a read and remove it
  // afterwards: its absence is no failure, and an empty one no change.
  test('a missing -wal file is neither an error nor a change', async ($, on) => {
    const clock = mock.clock(on)
    const ledger = shared()
    let isWalThere = false
    const stat = (name: string) => (name === 'ledger.db' ? ledger.stat(name) : isWalThere ? { size: 0, mtimeMs: 9 } : null)
    const calls = world(on, ledger.sqlite, undefined, undefined, { isUp: false, painted: [] }, { files: {}, stat })
    await start($)
    const ui = await openPane($)
    await clock.settle()
    const before = loads(calls)
    await clock.advance(3 * LOOK_MS)
    isWalThere = true
    await clock.advance(LOOK_MS)
    expect(loads(calls)).toBe(before)
    expect(await ui.find({ type: 'Text', text: /Ledger error/ })).toBeUndefined()
    ledger.write('After')
    await clock.advance(LOOK_MS)
    expect((await ui.find({ key: TICKET }))?.text).toMatch(/After/)
    await ui.unmount()
  })

  // By it the terminal view knows whether an answer would reach the chat.
  test('a chat says that it is open while it is, now and then', async ($, on) => {
    const clock = mock.clock(on)
    const ledger = shared()
    let id = 's1'
    const signs: [string, string][] = []
    const at = (chat: string): string => `/home/pat/.claude/ledger-pane/chats/${chat}.json`
    // Every file here was written at the time 1, and the ledger's copies are none of its.
    await clock.advance(2 * 86_400_000)
    const calls = world(on, ledger.sqlite, undefined, undefined, { isUp: false, painted: [] }, { files: { [at('left')]: '{}' }, stat: ledger.stat, id: () => id, signs })
    await start($)
    await clock.advance(LOOK_MS)
    expect(signs.map(([path]) => path)).toEqual([at('s1')])
    expect(JSON.parse(signs[0]?.[1] ?? '')).toMatchObject({ project: ROOT, carries: [] })
    // One left long ago is cleared away.
    expect(calls.deleted).toContain(at('left'))
    await clock.advance(20_000)
    expect(signs.length).toBe(1)
    await clock.advance(12_000)
    expect(signs.length).toBe(2)
    // After a /clear it is another chat.
    await $.session.end({ reason: 'clear', sessionId: 's1' } as never)
    expect(calls.deleted.at(-1)).toBe(at('s1'))
    id = 's2'
    await clock.advance(LOOK_MS)
    expect(signs.at(-1)?.[0]).toBe(at('s2'))
    await $.session.end({ reason: 'other', sessionId: 's2' } as never)
    expect(calls.deleted.at(-1)).toBe(at('s2'))
  })

  // The look is a convenience: when it fails, the pane goes on as it was,
  // says nothing, and starts no read, and the next look may succeed.
  test('a look that fails does no harm, and the next goes on', async ($, on) => {
    const clock = mock.clock(on)
    const ledger = shared()
    let isReadable = true
    const stat = (name: string) => (isReadable ? ledger.stat(name) : null)
    const calls = world(on, ledger.sqlite, undefined, undefined, { isUp: false, painted: [] }, { files: {}, stat })
    await start($)
    const ui = await openPane($)
    await clock.settle()
    const before = loads(calls)
    isReadable = false
    ledger.write('After')
    await clock.advance(2 * LOOK_MS)
    expect(loads(calls)).toBe(before)
    expect(await ui.find({ type: 'Text', text: /Ledger error/ })).toBeUndefined()
    isReadable = true
    await clock.advance(LOOK_MS)
    expect((await ui.find({ key: TICKET }))?.text).toMatch(/After/)
    await ui.unmount()
  })

  // A slow read must not have more started behind it at each interval.
  test('a look waits for the one before', async ($, on) => {
    const clock = mock.clock(on)
    const ledger = shared()
    let release = (): void => undefined
    let isHeld = false
    const sqlite = async (sql: string): Promise<string> => {
      if (isHeld && isItemsLoad(sql)) await new Promise<void>(resolve => (release = resolve))
      return ledger.sqlite(sql)
    }
    const calls = world(on, sqlite, undefined, undefined, { isUp: false, painted: [] }, { files: {}, stat: ledger.stat })
    await start($)
    await toggle($)
    await clock.settle()
    const before = loads(calls)
    isHeld = true
    ledger.write('After')
    await clock.advance(4 * LOOK_MS)
    expect(loads(calls)).toBe(before + 1)
    isHeld = false
    release()
    await clock.settle()
    await clock.advance(LOOK_MS)
    expect(loads(calls)).toBe(before + 1)
  })
})

describe('an item another agent raised', () => {
  const THEIRS = 'mcp:S-0009'
  const base = { ledger_session: 'S-0002', session_id: THEIRS, reported_at: '2026-12-21T12:00:00.000Z' }
  const decided = (isOpen: boolean, raiser: string) => ({
    ...ticketRow('', 'D-A9Z6', base),
    kind: 'decision',
    title: 'Which store?',
    status: isOpen ? 'open' : 'resolved',
    settled_at: isOpen ? null : '2026-12-21T13:00:00.000Z',
    session_id: raiser,
    answer: null,
    held: null,
    edited_at: null,
  })
  const ticketed = (isOpen: boolean, raiser: string) =>
    ticketRow('jira', 'PROJ-1', { ...base, settled_at: isOpen ? null : '2026-12-21T13:00:00.000Z', session_id: raiser })
  /** The test session's ledger session, to move an item into, and the one the item is in. */
  const TWO_SESSIONS = JSON.stringify([JSON.parse(UNASKED)[0], { ...JSON.parse(UNASKED)[0], id: 'S-0002', name: 'Oct 26' }])

  const TOPIC =
    '[{"project":"/work/repo","id":"T-0001","name":"Parser","archived_at":null,"created_at":"2026-10-25T12:00:00.000Z","updated_at":"2026-10-25T12:00:00.000Z"}]'

  type Act = {
    does: string
    row: (raiser: string) => Record<string, unknown>
    press: (ui: Awaited<ReturnType<typeof openPane>>, $: Engine) => Promise<unknown>
    // What only the script that does it holds.
    script: string
  }
  const ACTS: Act[] = [
    {
      does: 'resolving it',
      row: raiser => decided(true, raiser),
      press: async (ui, $) => {
        await ui.press({ key: 'resolve' })
        await $.ui.input({ plugin: 'ledger-pane', key: 'resolution', text: 'SQLite' })
      },
      script: 'settled_at = json_extract(',
    },
    { does: 'dropping it', row: raiser => decided(true, raiser), press: ui => ui.press({ key: 'drop' }), script: 'settled_at = json_extract(' },
    { does: 'reopening it', row: raiser => decided(false, raiser), press: ui => ui.press({ key: 'reopen' }), script: "SET status = 'open'" },
    {
      does: 'promoting it',
      row: raiser => decided(true, raiser),
      press: async ui => {
        await ui.press({ key: 'promote' })
        await ui.press({ key: 'create' })
      },
      script: 'SET promoted_to =',
    },
    { does: 'untracking a ticket', row: raiser => ticketed(true, raiser), press: ui => ui.press({ key: 'untrack' }), script: '"action":"untracked"' },
    {
      does: 'moving it to a new session',
      row: raiser => decided(true, raiser),
      press: async ui => {
        await ui.press({ key: 'move' })
        await ui.press({ key: 'up' })
        await ui.press({ key: JSON.stringify({ row: 'topic', project: ROOT, topic: 'T-0001' }) })
        await ui.press({ key: 'move-here' })
      },
      script: 'UPDATE items SET ledger_session',
    },
    { does: 'marking a ticket done', row: raiser => ticketed(true, raiser), press: ui => ui.press({ key: 'done' }), script: 'reported_at = CASE status' },
    { does: 'reopening a ticket', row: raiser => ticketed(false, raiser), press: ui => ui.press({ key: 'reopen' }), script: 'reported_at = CASE status' },
    {
      does: 'moving it to another session',
      row: raiser => decided(true, raiser),
      press: async ui => {
        await ui.press({ key: 'move' })
        await ui.press({ key: JSON.stringify({ row: 'session', project: ROOT, session: 'S-0001' }) })
        await ui.press({ key: 'move-here' })
      },
      script: 'UPDATE items SET ledger_session',
    },
  ]
  for (const { does, row, press, script } of ACTS) {
    // The change is the raising agent's to hear of; told to Claude, it would
    // set it on work that is not its own.
    for (const [raiser, hearer] of [
      [THEIRS, THEIRS],
      ['an earlier session', 's1'],
    ] as const) {
      test(`${does} is told to ${raiser === THEIRS ? 'that agent' : 'this session when Claude raised it'}`, async ($, on) => {
        const held = row(raiser)
        const calls = world(
          on,
          sql =>
            isItemsLoad(sql)
              ? JSON.stringify([held])
              : sql.includes('FROM sessions\nORDER BY')
                ? TWO_SESSIONS
                : sql.includes('FROM topics\nORDER BY')
                  ? TOPIC
                  : '',
          argv => (argv[1] === 'create' ? 'probe-1z1\n' : argv[1] === 'config' ? 'probe\n' : '[]'),
        )
        await start($)
        const ui = await openPane($)
        if (held.settled_at !== null) await ui.press({ key: 'show done' })
        await ui.press({ key: JSON.stringify({ row: 'item', project: ROOT, tracker: held.tracker, id: held.id }) })
        await press(ui, $)
        expect(calls.sql.find(sql => sql.includes(script))).toContain(`"sessionId":"${hearer}"`)
        await ui.unmount()
      })
    }
  }
})

describe('answering another agent’s decision', () => {
  const ITEM = JSON.stringify({ row: 'item', project: ROOT, tracker: '', id: 'D-A9Z6' })
  const OPTION_B = `option ${ROOT} D-A9Z6 1`
  const ELSE = `option ${ROOT} D-A9Z6 else`
  const SAVED = 'Saved. The agent sees it the next time it uses the ledger; send it a message if it is waiting.'
  const UNSAVED = 'D-A9Z6 was settled or reworded since, so the answer was not saved. Look at it again.'
  // What only the script recording an answer holds.
  const LOGGED = 'INTO held_answers'

  /** Opens the pane on a decision of another agent's, expanded; `isFound` is whether it is still open when answered. */
  const expanded = async ($: Engine, on: On, isFound = true, answer: unknown = null) => {
    const row = {
      ...ticketRow('', 'D-A9Z6', { reported_at: null, session_id: 'mcp:S-0009' }),
      kind: 'decision',
      title: 'Which way?',
      status: 'open',
      options: '["(a) Up","(b) Down"]',
      answer: answer === null ? null : JSON.stringify(answer),
      edited_at: null,
    }
    const seen = { submitted: 0, filled: 0, toasts: [] as string[] }
    on('ui.toast', (_$, e) => {
      seen.toasts.push(e.text)
      return { value: undefined }
    })
    on('prompt.submit', (_$, e) => {
      seen.submitted += 1
      return { text: e.text }
    })
    on('prompt.fill', () => {
      seen.filled += 1
      return { isFilled: true }
    })
    // The row as the ledger holds it, for a test to change under the pane.
    // What the person does while the answer is being written, once.
    const reopen: { during?: () => Promise<unknown> } = {}
    const calls = world(on, async sql => {
      if (isItemsLoad(sql)) return JSON.stringify([row])
      if (!sql.includes(LOGGED)) return unasked(sql)
      const { during } = reopen
      delete reopen.during
      await during?.()
      return `[{"outcome":"${isFound ? 'saved' : 'refused'}"}]`
    })
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: ITEM })
    return { calls, seen, ui, row, reopen }
  }

  // Sent as a prompt, the answer would set Claude on another agent's work: it
  // is only saved, for the agent that asked.
  test('an option is saved for that agent and never sent to Claude', async ($, on) => {
    const { calls, seen, ui } = await expanded($, on)
    await ui.press({ key: OPTION_B })
    const logged = calls.sql.find(sql => sql.includes(LOGGED))
    expect(logged).toContain('"action":"answered","detail":"(b) Down"')
    expect(logged).toContain('"receiver":"mcp:S-0009"')
    expect(seen).toEqual({ submitted: 0, filled: 0, toasts: [SAVED] })
    await ui.unmount()
  })

  // The prompt box is Claude's, so a reply to another agent is written in the
  // pane; an empty one says nothing and is not kept.
  test('Something else… takes the reply in the pane', async ($, on) => {
    const { calls, seen, ui } = await expanded($, on)
    await ui.press({ key: ELSE })
    await $.ui.input({ plugin: 'ledger-pane', key: 'reply', text: '  ' })
    expect(calls.sql.some(sql => sql.includes(LOGGED))).toBe(false)
    expect(await ui.find({ key: 'reply' })).toBeUndefined()

    await ui.press({ key: ELSE })
    // Text set on the field, even none, could be drawn over what is being typed.
    expect((await ui.find({ key: 'reply' }))?.props.value).toBeUndefined()
    await $.ui.input({ plugin: 'ledger-pane', key: 'reply', text: ' neither, wait ' })
    expect(calls.sql.find(sql => sql.includes(LOGGED))).toContain('"action":"replied","detail":"neither, wait"')
    expect(seen).toEqual({ submitted: 0, filled: 0, toasts: [SAVED] })
    expect(await ui.find({ key: 'reply' })).toBeUndefined()
    await ui.unmount()
  })

  // An answer is held to the wording the person read, which for a decision
  // edited before that is the edited one.
  test('an answer to a decision edited earlier is saved', async ($, on) => {
    const { calls, ui, row } = await expanded($, on)
    Object.assign(row, { edited_at: '2026-12-21T13:00:00.000Z' })
    await callQuery($, { kind: 'decision' })
    await ui.press({ key: OPTION_B })
    expect(calls.sql.find(sql => sql.includes(LOGGED))).toContain('"editedAt":"2026-12-21T13:00:00.000Z"')
    await ui.unmount()
  })

  // Its agent may have settled it since the pane read it, and then the answer
  // reaches no one: the person must not be told that it was saved.
  test('an answer to one settled since is said not to be saved', async ($, on) => {
    const { seen, ui } = await expanded($, on, false)
    await ui.press({ key: OPTION_B })
    expect(seen.toasts).toEqual([UNSAVED])
    await ui.unmount()
  })

  // The reply takes time to write, and the open pane goes on looking. What was
  // typed must not vanish unsaid when the decision was settled, or be given as
  // the answer to wording the person had not seen when they began.
  for (const [what, change] of [
    ['settled', { status: 'resolved', settled_at: '2026-12-21T13:00:00.000Z' }],
    ['reworded', { title: 'Delete it?', edited_at: '2026-12-21T13:00:00.000Z' }],
  ] as const) {
    test(`a reply to one ${what} while it was typed is said not to be saved`, async ($, on) => {
      const { calls, seen, ui, row } = await expanded($, on, false)
      await ui.press({ key: ELSE })
      Object.assign(row, change)
      // Reading the ledger for Claude refreshes the pane, as its own look does.
      await callQuery($, { kind: 'decision' })
      await $.ui.input({ plugin: 'ledger-pane', key: 'reply', text: 'neither' })
      expect(seen.toasts).toEqual([UNSAVED])
      // Held to the wording there when the field was opened, not to the new one.
      expect(calls.sql.find(sql => sql.includes(LOGGED))).toContain('"editedAt":null')
      // It took writing, so it is there to send again or copy.
      expect((await ui.find({ key: 'reply' }))?.props.value).toBe('neither')

      // Entered again, it answers the wording now shown above the field.
      await $.ui.input({ plugin: 'ledger-pane', key: 'reply', text: 'neither still' })
      const again = calls.sql.findLast(sql => sql.includes(LOGGED))
      expect(again).toContain(what === 'reworded' ? '"editedAt":"2026-12-21T13:00:00.000Z"' : '"editedAt":null')
      expect(again).toContain('"detail":"neither still"')
      await ui.unmount()
    })
  }

  // An error says nothing of new wording, so the reply is still for the old.
  test('a reply sent again after a failed write is still for the wording read', async ($, on) => {
    const { calls, ui, row, reopen } = await expanded($, on)
    await ui.press({ key: ELSE })
    reopen.during = async () => {
      Object.assign(row, { title: 'Delete it?', edited_at: '2026-12-21T13:00:00.000Z' })
      throw new Error('database is locked')
    }
    await $.ui.input({ plugin: 'ledger-pane', key: 'reply', text: 'neither' })
    expect((await ui.find({ key: 'reply' }))?.props.value).toBe('neither')
    await $.ui.input({ plugin: 'ledger-pane', key: 'reply', text: 'neither' })
    const logged = calls.sql.filter(sql => sql.includes(LOGGED))
    expect(logged.length).toBe(2)
    expect(logged[1]).toContain('"editedAt":null')
    await ui.unmount()
  })

  // Saving takes a moment, in which Enter may be pressed again.
  test('a reply entered twice is saved once', async ($, on) => {
    const { calls, seen, ui } = await expanded($, on)
    await ui.press({ key: ELSE })
    const enter = () => $.ui.input({ plugin: 'ledger-pane', key: 'reply', text: 'neither' })
    // The second finds the field gone when the first is already saved.
    await Promise.allSettled([enter(), enter()])
    expect(calls.sql.filter(sql => sql.includes(LOGGED)).length).toBe(1)
    expect(seen.toasts).toEqual([SAVED])
    await ui.unmount()
  })

  // A field opened while a reply is being saved is a new one, not the reply's
  // to close, nor to fill with what was refused.
  for (const isFound of [true, false]) {
    test(`a reply ${isFound ? 'saved' : 'refused'} leaves a field opened since alone`, async ($, on) => {
      const { reopen, ui } = await expanded($, on, isFound)
      await ui.press({ key: ELSE })
      reopen.during = () => ui.press({ key: ELSE })
      await $.ui.input({ plugin: 'ledger-pane', key: 'reply', text: 'neither' })
      const field = await ui.find({ key: 'reply' })
      expect(field).toBeDefined()
      expect(field?.props.value).toBeUndefined()
      await ui.unmount()
    })
  }

  // While the field is open a digit is typed into it, and must not answer; and
  // another prompt takes its place rather than standing beside it.
  test('the field takes the digits, and gives way to another prompt', async ($, on) => {
    const { ui } = await expanded($, on)
    await ui.press({ key: ELSE })
    expect((await ui.find({ key: OPTION_B }))?.props.hotkey).toBeUndefined()
    await ui.press({ key: ITEM })
    await ui.press({ key: 'resolve' })
    expect(await ui.find({ key: 'reply' })).toBeUndefined()
    expect(await ui.find({ key: 'resolution' })).toBeDefined()
    await ui.unmount()
  })

  // Not tested: `Something else…` left out where a surface has no text field,
  // which Claude Code's mobile app had not in older versions, be it for another
  // agent's decision or, while answers are held, for Claude's. Every surface
  // the kit draws has one.

  // The person reads whom the answer waits for, and does not wait on Claude.
  test('the detail says which agent the answer awaits', async ($, on) => {
    const { ui } = await expanded($, on, true, { action: 'answered', detail: '(b) Down', at: new Date(2026, 11, 5, 12).toISOString() })
    expect(await ui.find({ type: 'Text', text: 'Answered (b), Dec 5 · awaiting the agent that raised it' })).toBeDefined()
    await ui.unmount()
  })
})

describe('settling a decision from an out-of-date pane', () => {
  const ITEM = JSON.stringify({ row: 'item', project: ROOT, tracker: '', id: 'D-A9Z6' })
  /** The decision's row as `load` reads it, resolved with SQLite unless it is open. */
  const row = (isOpen: boolean): string =>
    '{"project":"/work/repo","id":"D-A9Z6","ledger_session":"S-0001","kind":"decision","tracker":"","title":"Which store?",' +
    `"status":"${isOpen ? 'open' : 'resolved'}","options":"[]","resolution":${isOpen ? 'null' : '"SQLite"'},"source":"tool",` +
    '"promoted_to":null,"session_id":"s1","created_at":"2026-12-05T12:00:00.000Z","updated_at":"2026-12-05T12:00:00.000Z",' +
    `"settled_at":${isOpen ? 'null' : '"2026-12-05T13:00:00.000Z"'},"answer":null}`

  /**
   * A ledger whose decision reads as open until something is written about
   * it, by when another session has settled it; `write` answers the write.
   */
  const settledMeanwhile = (write: string) => {
    let isOpen = true
    return (sql: string): string => {
      if (sql.includes('UPDATE items SET')) {
        isOpen = false
        return write
      }
      return isItemsLoad(sql) ? `[${row(isOpen)}]` : unasked(sql)
    }
  }

  /** Gathers the toasts the plugin shows. */
  const toastsOf = (on: On): string[] => {
    const shown: string[] = []
    on('ui.toast', (_$, e) => {
      shown.push(e.text)
      return { value: undefined }
    })
    return shown
  }

  // The person acts on a row another session settled since it was read: the
  // key must not replace that answer, and must say what it is.
  test('d leaves it as it was settled, and says how', async ($, on) => {
    const toasts = toastsOf(on)
    const calls = world(on, settledMeanwhile('[{"settled":0,"status":"resolved","resolution":"SQLite"}]'))
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: 'drop' })
    expect(toasts).toEqual(['D-A9Z6 is already resolved: SQLite.'])
    expect(await ui.find({ key: 'drop' })).toBeUndefined()
    // Claude is told only of what the person did, so it must be theirs.
    expect(calls.sql.find(sql => sql.includes('UPDATE items SET'))).toContain('"actor":"person"')
    await ui.unmount()
  })

  // The same for r, whose prompt stays open while the person decides what to
  // write.
  test('r leaves it as it was settled, and says how', async ($, on) => {
    const toasts = toastsOf(on)
    world(on, settledMeanwhile('[{"settled":0,"status":"resolved","resolution":"SQLite"}]'))
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: 'resolve' })
    await $.ui.input({ plugin: 'ledger-pane', key: 'resolution', text: 'JSON' })
    expect(toasts).toEqual(['D-A9Z6 is already resolved: SQLite.'])
    expect(await ui.find({ key: 'resolution' })).toBeUndefined()
    await ui.unmount()
  })

  const REWORDED = 'D-A9Z6 was reworded since you read it, so nothing was changed. Look at it again.'
  const EDITED = '2026-12-05T12:30:00.000Z'
  /** A ledger whose decision stays open and is reworded once `ledger.isReworded`, refusing the first write. */
  const reworded = () => {
    const ledger = { isReworded: false, writes: 0 }
    const answer = (sql: string): string => {
      if (sql.includes('UPDATE items SET')) {
        ledger.isReworded = true
        ledger.writes += 1
        return ledger.writes === 1 ? '[{"settled":0,"status":"open","resolution":null}]' : '[{"settled":1,"status":"resolved","resolution":"JSON"}]'
      }
      if (!isItemsLoad(sql)) return unasked(sql)
      const now = JSON.parse(row(true))
      return JSON.stringify([ledger.isReworded ? { ...now, title: 'Which store not?', edited_at: EDITED } : { ...now, edited_at: null }])
    }
    return { ledger, answer }
  }

  // What the person wrote was for the old question: it must be neither saved
  // for the new one nor lost.
  test('r does not resolve one reworded while they typed, and keeps the words', async ($, on) => {
    const toasts = toastsOf(on)
    const { ledger, answer } = reworded()
    const calls = world(on, answer)
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: 'resolve' })
    expect((await ui.find({ key: 'resolution' }))?.props.value).toBeUndefined()
    // The pane may well show the new wording before Enter is pressed.
    ledger.isReworded = true
    await callQuery($, { kind: 'decision' })
    await $.ui.input({ plugin: 'ledger-pane', key: 'resolution', text: 'JSON' })
    expect(toasts).toEqual([REWORDED])
    const writes = () => calls.sql.filter(sql => sql.includes('UPDATE items SET'))
    expect(writes()[0]).toContain('"editedAt":null')
    expect((await ui.find({ key: 'resolution' }))?.props.value).toBe('JSON')

    // Entered again, it is for the wording now shown above the field.
    await $.ui.input({ plugin: 'ledger-pane', key: 'resolution', text: 'JSON' })
    expect(writes()[1]).toContain(`"editedAt":"${EDITED}"`)
    expect(toasts).toEqual([REWORDED])
    expect(await ui.find({ key: 'resolution' })).toBeUndefined()
    await ui.unmount()
  })

  // An error says nothing of new wording, so what is sent again is still for the
  // old, and is refused with the reason.
  test('r sent again after a failed write is still for the wording read', async ($, on) => {
    const toasts = toastsOf(on)
    const { ledger, answer } = reworded()
    let isBroken = true
    const calls = world(on, sql => {
      if (isBroken && sql.includes('UPDATE items SET')) {
        isBroken = false
        throw new Error('database is locked')
      }
      return answer(sql)
    })
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: 'resolve' })
    ledger.isReworded = true
    await $.ui.input({ plugin: 'ledger-pane', key: 'resolution', text: 'JSON' })
    expect(toasts).toEqual([])
    expect((await ui.find({ key: 'resolution' }))?.props.value).toBe('JSON')
    await $.ui.input({ plugin: 'ledger-pane', key: 'resolution', text: 'JSON' })
    expect(toasts).toEqual([REWORDED])
    expect(calls.sql.findLast(sql => sql.includes('UPDATE items SET'))).toContain('"editedAt":null')
    await ui.unmount()
  })

  test('d does not drop one reworded since it was shown', async ($, on) => {
    const toasts = toastsOf(on)
    const calls = world(on, reworded().answer)
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: 'drop' })
    expect(toasts).toEqual([REWORDED])
    expect(calls.sql.find(sql => sql.includes('UPDATE items SET'))).toContain('"editedAt":null')
    expect(await ui.find({ key: 'drop' })).toBeDefined()
    await ui.unmount()
  })

  // Reopening what another session has reopened already changes nothing, and
  // the key must not seem to have failed unseen.
  test('o on a decision open already says so', async ($, on) => {
    const toasts = toastsOf(on)
    world(on, sql => (isItemsLoad(sql) ? `[${row(false)}]` : unasked(sql)))
    await start($)
    const ui = await openPane($)
    await ui.press({ key: 'show done' })
    await ui.press({ key: ITEM })
    await ui.press({ key: 'reopen' })
    expect(toasts).toEqual(['D-A9Z6 is open already, or no longer in the ledger.'])
    await ui.unmount()
  })

  // The same for a decision cleared from the ledger meanwhile.
  test('a decision gone from the ledger is said to be', async ($, on) => {
    const toasts = toastsOf(on)
    world(on, settledMeanwhile(''))
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: 'drop' })
    expect(toasts).toEqual(['D-A9Z6 is no longer in the ledger.'])
    await ui.unmount()
  })

  // Promotion must write only the bead: the standing the pane last read may
  // be out of date, and writing it back would reopen the decision.
  test('p writes the bead and no standing', async ($, on) => {
    toastsOf(on)
    const calls = world(on, settledMeanwhile('[{"item_id":"D-A9Z6"}]'), argv =>
      argv[1] === 'create' ? 'probe-1z1\n' : argv[1] === 'config' ? 'probe\n' : '[]',
    )
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: 'promote' })
    await ui.press({ key: 'create' })
    const written = calls.sql.find(sql => sql.includes('UPDATE items SET') && sql.includes('promoted_to ='))
    expect(written).toContain('"bead":"probe-1z1"')
    expect(written).not.toMatch(/status =|settled_at =|resolution =/)
    await ui.unmount()
  })
})

describe('answering a decision from the pane', () => {
  /** An open decision row of the test session, as `load` reads it, with the answer `load` builds. */
  const decisionRow = (status: string, answer: string | null = null, id = 'D-A9Z6'): string =>
    `{"project":"/work/repo","id":"${id}",` +
    '"ledger_session":"S-0001","kind":"decision","tracker":"","title":"Which way?",' +
    `"status":"${status}","options":"[\\"(a) Up\\",\\"(b) Down\\"]","resolution":null,"source":"tool","promoted_to":null,` +
    '"session_id":"s1","created_at":"2026-12-05T12:00:00.000Z","updated_at":"2026-12-05T12:00:00.000Z",' +
    `"settled_at":null,"answer":${answer === null ? 'null' : JSON.stringify(answer)}}`
  // December 5 where the test runs: the pane prints the reader's local day,
  // so a time fixed in UTC would be another day in some time zones.
  const ANSWERED_AT = new Date(2026, 11, 5, 12).toISOString()
  const ITEM = JSON.stringify({ row: 'item', project: ROOT, tracker: '', id: 'D-A9Z6' })
  const OPTION_B = `option ${ROOT} D-A9Z6 1`
  const ELSE = `option ${ROOT} D-A9Z6 else`
  // What only the script taking the person's answer in the pane holds.
  const GIVING = 'INTO held_answers'
  // What only the script recording a reply the person sent themselves holds.
  const LOGGED = "'person', json_extract("

  /** A ledger holding the decisions as `rows` say, the session unasked. */
  const holding = (...rows: string[]) => (sql: string): string =>
    sql.includes('FROM items\nWHERE kind IN') ? `[${rows.join(',')}]` : unasked(sql)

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

  /** The decisions of {@link waiting}, all of this chat's: each answer that waits is to the next. */
  const ASKED = ['D-A9Z6', 'D-B2C3', 'D-C4D5']

  /**
   * A ledger in which answers wait to its open decisions, given by the
   * person outside Claude Code. `write` adds some, as another program does;
   * `asker` is the chat they are for, `chats` gathers whose were taken, `left` counts how often those taken were
   * left waiting again, and `fails` makes the scripts holding it fail. An option pressed is
   * dealt with as `outcome` says. `held` are answers of a set that is complete, for this chat, until they are sent,
   * and `kept` those held to the decisions in their order that wait for the batch to be left; `isOn` is its switch.
   */
  const waiting = (...given: string[]) => {
    let wrote = 1
    let taken: string[] = []
    const ledger = {
      asker: 's1',
      chats: [] as string[][],
      given,
      held: [] as string[],
      kept: [] as string[],
      isOn: false,
      left: 0,
      outcome: 'saved' as 'saved' | 'held' | 'refused',
      fails: null as string | null,
      rows: () =>
        ASKED.map((id, at) => {
          const said = ledger.kept[at]
          const held = said === undefined ? null : JSON.stringify({ action: 'answered', detail: said, at: ANSWERED_AT, stands: 1 })
          return JSON.stringify({ ...JSON.parse(decisionRow('open', null, id)), held })
        }),
      write: (...answers: string[]) => {
        given.push(...answers)
        wrote += 1
      },
      stat: (name: string) => (name === 'ledger.db' ? { size: 4096, mtimeMs: wrote } : null),
      sqlite: (sql: string): string | null => {
        if (ledger.fails !== null && sql.includes(ledger.fails)) return null
        if (sql.includes(SEEKING)) return given.length > 0 ? JSON.stringify([{ session_id: ledger.asker }]) : ''
        if (sql.includes(COMPLETE)) return ledger.held.length > 0 ? JSON.stringify([{ receiver: ledger.asker }]) : ''
        if (sql.includes(GIVING)) {
          wrote += 1
          if (ledger.outcome === 'saved') given.push(/"detail":"(.*?)"/.exec(sql)?.[1] ?? '')
          return JSON.stringify([{ outcome: ledger.outcome }])
        }
        if (sql.includes('AS is_on')) return JSON.stringify([{ is_on: ledger.isOn ? 1 : 0, held: ledger.kept.length }])
        if (sql.includes('UPDATE batch SET is_on = 1')) {
          ledger.isOn = true
          return ''
        }
        if (sql.includes('DELETE FROM held_answers WHERE (project')) {
          const named = ASKED.slice(0, ledger.kept.length).filter(id => sql.includes(`"${id}"`))
          ledger.kept = ledger.kept.filter((_, at) => !named.includes(ASKED[at] ?? ''))
          return JSON.stringify(named.map(id => ({ item_id: id })))
        }
        if (sql.includes(LETTING_GO)) {
          wrote += 1
          const isLeft = sql.includes('UPDATE batch SET is_on = 0')
          const going = [...ledger.held.splice(0), ...(isLeft ? ledger.kept.splice(0) : [])]
          if (isLeft) ledger.isOn = false
          given.push(...going)
          return JSON.stringify([{ sent: going.length }])
        }
        if (sql.includes(TAKING)) {
          wrote += 1
          ledger.chats.push(JSON.parse(/json_each\('(.*?)'\)/.exec(sql)?.[1] ?? '[]'))
          taken = given.splice(0)
          return JSON.stringify(
            taken.map((detail, at) => ({ seq: 9 + at, project: ROOT, tracker: '', item_id: ASKED[at], at: ANSWERED_AT, action: 'replied', detail })),
          )
        }
        if (sql.includes(LEAVING)) {
          wrote += 1
          ledger.left += 1
          given.unshift(...taken)
          taken = []
        }
        return holding(...ledger.rows())(sql)
      },
    }
    return ledger
  }
  // What only the scripts seeking answers, seeking complete sets, sending those, taking
  // answers, and leaving them waiting again, hold.
  const SEEKING = 'SELECT DISTINCT w.session_id'
  const COMPLETE = 'SELECT DISTINCT held_answers.receiver'
  const LETTING_GO = 'CREATE TEMP TABLE going'
  const TAKING = 'UPDATE events AS w SET delivered = 1'
  const LEAVING = 'SET delivered = 0'

  /** A session whose ledger is `ledger`, and the clock its looks go by. */
  const lookingAt = (on: On, ledger: ReturnType<typeof waiting>, machine: Partial<Machine> = {}, pane?: PaneSurface) => {
    const clock = mock.clock(on)
    on('turn.start', (_$, e) => ({ turnId: e.turnId }))
    on('turn.complete', (_$, e) => ({ text: e.answer }))
    const calls = world(on, sql => ledger.sqlite(sql), undefined, undefined, pane, { files: {}, stat: ledger.stat, ...machine })
    return { clock, calls }
  }

  const FORK = '{"type":"derived-from","v":1,"sessionId":"s1","sessions":[{"type":"claude_code_session","id":"s0","via":"fork"}]}\n'
  const wentOnAs = (id: string) => `{"type":"continued-in","timestamp":"2026-12-22T12:00:00Z","sessionId":"s0","continuedInSessionId":"${id}"}\n`

  /** A turn of the chat, or of a subagent, beginning and ending. */
  const begin = ($: Engine, agentId?: string) =>
    $.turn.start({ turnId: 't1', text: '', ...(agentId === undefined ? {} : { agentId }) } as Parameters<Engine['turn']['start']>[0])
  const end = ($: Engine, agentId?: string, answer = '', reason = 'answer') =>
    $.turn.complete({ turnId: 't1', answer, durationMs: 1, isAborted: reason === 'aborted', reason, ...(agentId === undefined ? {} : { agentId }) } as Parameters<
      Engine['turn']['complete']
    >[0])

  /** The answers in each prompt sent, those of one prompt joined by `+`. */
  const said = (seen: { submitted: { text: string }[] }) =>
    seen.submitted.map(one => [...one.text.matchAll(/^ *Answer: (.*)$/gm)].map(match => match[1]).join('+'))

  /** What the person is told in passing. */
  const toasts = (on: On): string[] => {
    const told: string[] = []
    on('ui.toast', (_$, e) => {
      told.push(e.text)
      return { value: undefined }
    })
    return told
  }

  /** Opens the pane with the first decision expanded, for its options to be pressed. */
  const expandedPane = async ($: Engine) => {
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: ITEM })
    return ui
  }

  // Pressing an option is the person answering: it reaches Claude at once,
  // in their own words, naming the decision, and the ledger records only
  // that it was answered; Claude decides whether it settles the decision.
  test('an option row sends the answer and leaves the decision open', async ($, on) => {
    const ledger = waiting()
    const { calls } = lookingAt(on, ledger)
    const seen = promptBox(on)
    await start($)
    const ui = await expandedPane($)
    expect((await ui.find({ key: OPTION_B }))?.props.hotkey).toBe('2')
    expect(await ui.find({ key: ELSE })).toBeDefined()
    await ui.press({ key: OPTION_B })
    expect(seen.submitted).toEqual([
      {
        text: 'From the ledger pane: answering D-A9Z6 in repo › Unsorted › S-0001 "Oct 25", still open.\nQuestion: Which way?\nAnswer: (b) Down',
        asUser: true,
      },
    ])
    const given = calls.sql.find(sql => sql.includes(GIVING))
    expect(given).toContain('"action":"answered","detail":"(b) Down","receiver":"s1","isFromPane":true')
    expect(given).not.toContain('Which way?')
    expect(calls.sql.some(sql => sql.includes('UPDATE items SET'))).toBe(false)
    await ui.unmount()
  })

  // What such a chat asked reaches nobody else who could act on the answer.
  test('a chat in the background that nobody has come to is sent the answers to what it asked, and reminded', async ($, on) => {
    const ledger = waiting('one', 'two')
    const { clock } = lookingAt(on, ledger, { env: { CLAUDE_JOB_DIR: '/home/pat/.claude/jobs/3f0c12ab' } })
    const seen = promptBox(on)
    await start($)
    await clock.advance(LOOK_MS)
    expect(said(seen)).toEqual(['one+two'])
    await begin($)
    await end($)
    await clock.advance(LOOK_MS)
    await begin($)
    await end($)
    await clock.advance(LOOK_MS)
    expect(seen.submitted).toHaveLength(2)
    expect(seen.submitted[1]?.text).toContain('D-A9Z6')
  })

  test('who answers in the pane of a chat in the background has come to it', async ($, on) => {
    const signs: [string, string][] = []
    const { clock } = lookingAt(on, waiting(), { env: { CLAUDE_JOB_DIR: '/home/pat/.claude/jobs/3f0c12ab' }, signs })
    promptBox(on)
    await start($)
    const ui = await expandedPane($)
    const attended = () => signs.filter(([path]) => path.includes('/chats/')).map(([, text]) => (JSON.parse(text) as { attended: boolean }).attended)
    await clock.advance(LOOK_MS)
    expect(attended()).toEqual([false])
    await ui.press({ key: OPTION_B })
    await clock.advance(LOOK_MS)
    expect(attended()).toEqual([false, true])
    await ui.unmount()
  })

  // Saved before it is sent, so that nothing that stops it can lose it.
  test('an option Claude Code will not take waits, and the person is told so', async ($, on) => {
    const ledger = waiting()
    const { clock } = lookingAt(on, ledger)
    const told = toasts(on)
    let refuses = true
    const sent: string[] = []
    on('prompt.submit', (_$, e) => {
      if (refuses) return { drop: 'the session was stopped.' }
      sent.push(e.text)
      return { text: e.text }
    })
    await start($)
    const ui = await expandedPane($)
    await ui.press({ key: OPTION_B })
    expect(ledger.given).toEqual(['(b) Down'])
    expect(told.at(-1)).toBe("Not sent: the session was stopped. D-A9Z6's answer waits, and goes once Claude's next turn has ended.")
    // Not tried at every look, which would never end.
    const tries = told.length
    await clock.advance(5 * LOOK_MS)
    expect(told.length).toBe(tries)
    refuses = false
    await end($)
    await clock.advance(LOOK_MS)
    expect([sent.length, ledger.given]).toEqual([1, []])
    await ui.unmount()
  })

  // After Esc, Claude Code takes from a plugin only what answers an act of the
  // person's, and that only until the act's handler returns. That such a prompt
  // carries `consent` no hook is shown, and no test here sees; it was tried live.
  test('a press that sends something is not over before that has gone in', async ($, on) => {
    const ledger = waiting()
    const { clock } = lookingAt(on, ledger)
    let goesIn = () => {}
    let sent = 0
    on('prompt.submit', async (_$, e) => {
      sent += 1
      await new Promise<void>(resolve => {
        goesIn = resolve
      })
      return { text: e.text }
    })
    await start($)
    const ui = await expandedPane($)
    const isOver = async (key: string) => {
      const before = sent
      let over = false
      const pressed = ui.press({ key }).then(() => {
        over = true
      })
      while (sent === before && !over) await clock.advance(1)
      const early = over
      goesIn()
      await pressed
      return early
    }
    expect(await isOver(OPTION_B)).toBe(false)
    await begin($)
    await end($)
    ledger.isOn = true
    ledger.kept = ['(a) Up']
    await callQuery($, { kind: 'decision' })
    expect(await isOver('send')).toBe(false)
    expect(sent).toBe(2)
    await ui.unmount()
  })

  // The last answer of a batch lets the set go, and is a press like any other.
  test('the press that completes a batch sends it, and waits for no look', async ($, on) => {
    const ledger = waiting()
    lookingAt(on, ledger)
    const seen = promptBox(on)
    ledger.isOn = true
    ledger.outcome = 'held'
    await start($)
    const ui = await expandedPane($)
    ledger.held = ['(a) Up', '(b) Down']
    await ui.press({ key: OPTION_B })
    expect(said(seen)).toEqual(['(a) Up+(b) Down'])
    await ui.unmount()
  })

  // Sent by a look first, it would be refused after Esc, though the person had
  // just pressed.
  test('a look that comes while a press is handled leaves the sending to it', async ($, on) => {
    const ledger = waiting()
    const sent: string[] = []
    let stats = 0
    let byLook: number | null = null
    // The press looks at the file as it reads the ledger again, its answer
    // written, and once more as it begins to send, where a look overtakes it.
    const stating = async () => {
      if (ledger.given.length === 0 || byLook !== null) return
      stats += 1
      if (stats !== 2) return
      byLook = 0
      await clock.advance(LOOK_MS)
      for (let n = 0; n < 50; n += 1) await clock.advance(1)
      byLook = sent.length
    }
    const { clock } = lookingAt(on, ledger, { stating })
    on('prompt.submit', (_$, e) => {
      sent.push(e.text)
      return { text: e.text }
    })
    await start($)
    const ui = await expandedPane($)
    await ui.press({ key: OPTION_B })
    expect(byLook).toBe(0)
    expect(sent).toHaveLength(1)
    await ui.unmount()
  })

  test('a press that comes while a look is sending waits for that, and then sends what is left', async ($, on) => {
    const ledger = waiting('one')
    const { clock } = lookingAt(on, ledger)
    const sent: { text: string }[] = []
    let refuse = () => {}
    on('prompt.submit', async (_$, e) => {
      sent.push({ text: e.text })
      if (sent.length > 1) return { text: e.text }
      await new Promise<void>(resolve => {
        refuse = resolve
      })
      return { drop: 'not now' }
    })
    await start($)
    const ui = await expandedPane($)
    await clock.advance(LOOK_MS)
    expect(sent).toHaveLength(1)
    const pressed = ui.press({ key: OPTION_B })
    while (ledger.given.length === 0) await clock.advance(1)
    refuse()
    await pressed
    expect(said({ submitted: sent })[1]).toContain('(b) Down')
    expect(ledger.given).toEqual([])
    await ui.unmount()
  })

  // The last question of a set need not be answered for the others to go.
  for (const how of ['dropping', 'resolving'] as const) {
    test(`${how} the last question left sends what is held`, async ($, on) => {
      const ledger = waiting()
      lookingAt(on, ledger)
      const seen = promptBox(on)
      ledger.isOn = true
      await start($)
      const ui = await openPane($)
      await ui.press({ key: ITEM })
      ledger.held = ['(a) Up', '(b) Down']
      if (how === 'dropping') await ui.press({ key: 'drop' })
      else {
        await ui.press({ key: 'resolve' })
        await $.ui.input({ plugin: 'ledger-pane', key: 'resolution', text: 'Up' })
      }
      expect(said(seen)).toEqual(['(a) Up+(b) Down'])
      await ui.unmount()
    })
  }

  // The turn a prompt was to begin belongs to the chat that is gone.
  test('after a press and a `/clear`, the new chat gets its answers', async ($, on) => {
    const ledger = waiting()
    let id = 's1'
    const { clock } = lookingAt(on, ledger, { id: () => id })
    const seen = promptBox(on)
    await start($)
    const ui = await expandedPane($)
    await ui.press({ key: OPTION_B })
    await ui.press({ key: OPTION_B })
    expect(seen.submitted).toHaveLength(1)
    await $.session.end({ reason: 'clear', sessionId: 's1' } as Parameters<Engine['session']['end']>[0])
    ledger.asker = 's2'
    id = 's2'
    await clock.advance(2 * LOOK_MS)
    expect(seen.submitted).toHaveLength(2)
    await ui.unmount()
  })

  // The person does something, which may be what Claude Code waited for.
  test('another option pressed has what was refused tried again', async ($, on) => {
    const ledger = waiting('one')
    const { clock } = lookingAt(on, ledger)
    let refuses = true
    const sent: { text: string }[] = []
    on('prompt.submit', (_$, e) => {
      if (refuses) return { drop: 'not now' }
      sent.push({ text: e.text })
      return { text: e.text }
    })
    await start($)
    await clock.advance(LOOK_MS)
    refuses = false
    const ui = await expandedPane($)
    await ui.press({ key: OPTION_B })
    expect(said({ submitted: sent })).toEqual(['one+(b) Down'])
    await ui.unmount()
  })

  test('an option pressed while a turn runs is sent after it', async ($, on) => {
    const ledger = waiting()
    const { clock } = lookingAt(on, ledger)
    const told = toasts(on)
    const seen = promptBox(on)
    await start($)
    const ui = await expandedPane($)
    await begin($)
    await ui.press({ key: OPTION_B })
    await clock.advance(2 * LOOK_MS)
    expect([seen.submitted, told]).toEqual([[], ["Saved. Claude gets D-A9Z6's answer once this turn has ended."]])
    await end($)
    await clock.advance(LOOK_MS)
    expect(said(seen)).toEqual(['(b) Down'])
    await ui.unmount()
  })

  test('an option pressed that is held, or refused, is not sent', async ($, on) => {
    const ledger = waiting()
    const { clock } = lookingAt(on, ledger)
    const told = toasts(on)
    const seen = promptBox(on)
    await start($)
    const ui = await expandedPane($)
    ledger.outcome = 'held'
    await ui.press({ key: OPTION_B })
    ledger.outcome = 'refused'
    await ui.press({ key: OPTION_B })
    await clock.advance(2 * LOOK_MS)
    expect(seen.submitted).toEqual([])
    expect(told).toEqual([
      'The answer to D-A9Z6 is held. It goes when you press b, or when nothing is left to answer.',
      'D-A9Z6 was settled or reworded since, so the answer was not saved. Look at it again.',
    ])
    await ui.unmount()
  })

  // The person answered in a terminal beside their editor: the chat that asked
  // is idle, and no one will press anything in it.
  test('an answer given elsewhere is sent to an idle chat with its pane closed', async ($, on) => {
    const ledger = waiting()
    const { clock } = lookingAt(on, ledger)
    const seen = promptBox(on)
    await start($)
    await clock.advance(LOOK_MS)
    expect(seen.submitted).toEqual([])
    ledger.write('neither\nof them')
    await clock.advance(LOOK_MS)
    expect(seen.submitted).toEqual([
      {
        text: 'From the ledger pane: answering D-A9Z6 in repo › Unsorted › S-0001 "Oct 25", still open.\nQuestion: Which way?\nAnswer: neither\nof them',
        asUser: true,
      },
    ])
    expect(ledger.chats.at(-1)).toEqual(['s1'])
  })

  // Were they sent one to a turn, Claude would act on the first before it
  // had read the next.
  test('all that waits is sent in one prompt, and nothing while a turn runs', async ($, on) => {
    const ledger = waiting('one', 'two')
    const { clock } = lookingAt(on, ledger)
    const seen = promptBox(on)
    const told = toasts(on)
    await start($)
    await begin($)
    await clock.advance(3 * LOOK_MS)
    expect(said(seen)).toEqual([])
    await end($, 'a-subagent')
    await clock.advance(2 * LOOK_MS)
    expect(said(seen)).toEqual([])
    await end($)
    await clock.advance(3 * LOOK_MS)
    expect(said(seen)).toEqual(['one+two'])
    expect(told).toEqual(['Sending 2 answers to Claude.'])
    // What is given in the turn that these began waits for its end.
    ledger.write('three')
    await clock.advance(3 * LOOK_MS)
    expect(said(seen)).toHaveLength(1)
    await end($)
    await clock.advance(LOOK_MS)
    expect(said(seen)).toEqual(['one+two', 'three'])
  })

  // The person answers in peace, and Claude gets it all when they say so.
  test('b holds what is answered, and sends it all in one prompt', async ($, on) => {
    const ledger = waiting()
    const { clock } = lookingAt(on, ledger)
    const told = toasts(on)
    const seen = promptBox(on)
    await start($)
    const ui = await openPane($)
    expect(await ui.find({ type: 'Text', text: /^Batch on/ })).toBeUndefined()
    await ui.press({ key: 'batch' })
    expect((await ui.find({ type: 'Text', text: /^Batch on/ }))?.text).toBe('Batch on: what you answer is held until you press b')
    ledger.kept = ['(a) Up', '(b) Down']
    ledger.write()
    await clock.advance(LOOK_MS)
    expect((await ui.find({ type: 'Text', text: /^Batch on/ }))?.text).toBe('Batch on: 2 answers held · b sends them')
    expect((await ui.find({ key: ITEM }))?.text).toContain('✎ D-A9Z6 Which way? → (a) Up')
    expect(await ui.find({ type: 'Button', text: /2 held, 1 left · 3 \?/ })).toBeDefined()
    expect(seen.submitted).toEqual([])
    await ui.press({ key: 'send' })
    expect(said(seen)).toEqual(['(a) Up+(b) Down'])
    expect(await ui.find({ type: 'Text', text: /^Batch on/ })).toBeUndefined()
    expect(told).toEqual(['Your answers are held from now on. b sends them.', 'The batch is off. 2 answers go out.', 'Sending 2 answers to Claude.'])
    await ui.unmount()
  })

  // Taken back by itself, an answer is one the person is looking at; those
  // of a whole session are not all on the screen.
  test('w takes back one answer at once, and those of a row after a y', async ($, on) => {
    const ledger = waiting()
    lookingAt(on, ledger)
    const told = toasts(on)
    ledger.isOn = true
    ledger.kept = ['(a) Up', '(b) Down']
    await start($)
    const ui = await openPane($)
    expect(await ui.find({ key: 'take back' })).toBeUndefined()
    await ui.press({ key: JSON.stringify({ row: 'session', project: ROOT, session: 'S-0001' }) })
    await ui.press({ key: 'take back' })
    expect(ledger.kept).toHaveLength(2)
    expect(await ui.find({ type: 'Text', text: /Take back the 2 answers held in there\?/ })).toBeDefined()
    await ui.press({ key: 'cancel-take-back' })
    expect(ledger.kept).toHaveLength(2)
    await ui.press({ key: 'take back' })
    await ui.press({ key: 'confirm-take-back' })
    expect([ledger.kept, told.at(-1)]).toEqual([[], 'Took 2 answers back.'])
    ledger.kept = ['(a) Up', '(b) Down']
    await callQuery($, { kind: 'decision' })
    await ui.press({ key: ITEM })
    await ui.press({ key: 'take back' })
    // Only the first one's, which is D-A9Z6's.
    expect([ledger.kept, told.at(-1)]).toEqual([['(b) Down'], 'Took the answer back.'])
    await ui.unmount()
  })

  // A held answer must not pass for a sent one, nor one that will not be sent
  // for one that will.
  test('the detail says what is held, and what will not be sent', async ($, on) => {
    const ledger = waiting()
    lookingAt(on, ledger)
    ledger.isOn = true
    const rowWith = (held: unknown) => JSON.stringify({ ...JSON.parse(decisionRow('open')), held: JSON.stringify(held) })
    ledger.rows = () => [rowWith({ action: 'answered', detail: '(b) Down', at: ANSWERED_AT, stands: 1 })]
    await start($)
    const ui = await expandedPane($)
    expect(await ui.find({ type: 'Text', text: /^Answered \(b\) · held, not sent yet$/ })).toBeDefined()
    ledger.rows = () => [rowWith({ action: 'replied', detail: 'neither', at: ANSWERED_AT, stands: 0 })]
    await callQuery($, { kind: 'decision' })
    expect(await ui.find({ type: 'Text', text: /^Not sent, as the question was changed or answered since. You had/ })).toBeDefined()
    expect((await ui.find({ key: ITEM }))?.text).toContain('? D-A9Z6 Which way? [not sent: neither]')
    // It can be let go of though it would not be sent.
    expect(await ui.find({ key: 'take back' })).toBeDefined()
    await ui.unmount()
  })

  // Settled in another chat, the question takes the answer with it, and the
  // person would look for it in vain.
  test('an open pane says when a held answer went with its decision', async ($, on) => {
    const ledger = waiting()
    const { clock } = lookingAt(on, ledger)
    const told = toasts(on)
    ledger.isOn = true
    ledger.kept = ['(a) Up', '(b) Down']
    await start($)
    const ui = await openPane($)
    told.splice(0)
    const last = ledger.rows()[2] ?? ''
    ledger.kept = []
    ledger.rows = () => [decisionRow('dropped').replace('"settled_at":null', `"settled_at":"${ANSWERED_AT}"`), last]
    ledger.write()
    await clock.advance(LOOK_MS)
    expect(told.toSorted()).toEqual([
      'D-A9Z6 is dropped, so your answer to it is held no more.',
      'D-B2C3 is no longer in the ledger, so your answer to it is held no more.',
    ])
    ledger.write()
    await clock.advance(LOOK_MS)
    expect(told).toHaveLength(2)
    await ui.unmount()
  })

  // A desktop spare starts with no one at it, and is taken up later.
  test('a chat that a person comes to later says so then, as it is by then', async ($, on) => {
    const ledger = waiting()
    const { clock } = lookingAt(on, ledger)
    const told = toasts(on)
    await $.session.start({ cwd: ROOT, surface: null, isInteractive: false })
    ledger.isOn = true
    ledger.kept = ['(a) Up', '(b) Down']
    ledger.write()
    expect(told).toEqual([])
    await $.session.attach({ surface: 'desktop', clientId: 'desktop-2' })
    await clock.advance(1)
    expect(told).toEqual(['The ledger holds 2 answers of yours, in a batch. Press b in /ledger to send them.'])
  })

  // Claude settling it in the chat beside the pane reads the ledger anew by itself.
  test('an open pane says so too when this chat reads of it first', async ($, on) => {
    const ledger = waiting()
    lookingAt(on, ledger)
    const told = toasts(on)
    ledger.isOn = true
    ledger.kept = ['(a) Up']
    await start($)
    const ui = await openPane($)
    told.splice(0)
    ledger.kept = []
    ledger.rows = () => []
    ledger.write()
    await callQuery($, { kind: 'decision' })
    expect(told).toEqual(['D-A9Z6 is no longer in the ledger, so your answer to it is held no more.'])
    await ui.unmount()
  })

  // Read long ago, it may have been sent and settled since.
  test('a pane that is opened says nothing of what went before', async ($, on) => {
    const ledger = waiting()
    lookingAt(on, ledger)
    const told = toasts(on)
    ledger.isOn = true
    ledger.kept = ['(a) Up']
    await start($)
    told.splice(0)
    ledger.kept = []
    ledger.rows = () => []
    ledger.write()
    const ui = await openPane($)
    expect(told).toEqual([])
    await ui.unmount()
  })

  // Taken back in the terminal, or sent, the answer went as the person meant.
  test('an open pane says nothing of an answer whose decision is still open', async ($, on) => {
    const ledger = waiting()
    const { clock } = lookingAt(on, ledger)
    const told = toasts(on)
    ledger.isOn = true
    ledger.kept = ['(a) Up']
    await start($)
    const ui = await openPane($)
    told.splice(0)
    ledger.kept = []
    ledger.write()
    await clock.advance(LOOK_MS)
    expect(told).toEqual([])
    await ui.unmount()
  })

  // Asked of one row, the question must not wait for the next; and with an
  // item held to be moved, `x` must not mean two things.
  test('the question whether to take back has x to itself, and goes when the person goes on', async ($, on) => {
    const ledger = waiting()
    lookingAt(on, ledger)
    ledger.isOn = true
    ledger.kept = ['(a) Up']
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: 'move' })
    expect(await ui.find({ key: 'cancel-move' })).toBeDefined()
    await ui.press({ key: JSON.stringify({ row: 'session', project: ROOT, session: 'S-0001' }) })
    await ui.press({ key: 'take back' })
    expect(await ui.find({ key: 'confirm-take-back' })).toBeDefined()
    expect(await ui.find({ key: 'cancel-move' })).toBeUndefined()
    await ui.press({ key: ITEM })
    expect(await ui.find({ key: 'confirm-take-back' })).toBeUndefined()
    expect(ledger.kept).toHaveLength(1)
    await ui.unmount()
  })

  // It was pasted, or is an option an agent wrote.
  test('a held answer is shown as plain text', async ($, on) => {
    const ledger = waiting()
    lookingAt(on, ledger)
    ledger.kept = ['Up\u001b[31m\u202e now']
    await start($)
    const ui = await expandedPane($)
    const shown = (await ui.find({ key: ITEM }))?.text ?? ''
    expect(shown).toContain('→ Up')
    expect(shown).not.toMatch(/[\u001b\u202e]/)
    await ui.unmount()
  })

  // What goes through the prompt box reaches Claude at once.
  test('Something else… is answered in the pane while answers are held', async ($, on) => {
    const ledger = waiting()
    const { calls } = lookingAt(on, ledger)
    const seen = promptBox(on)
    ledger.isOn = true
    ledger.outcome = 'held'
    await start($)
    const ui = await expandedPane($)
    await ui.press({ key: ELSE })
    expect(seen.filled).toEqual([])
    expect((await ui.find({ key: 'reply' }))?.props.placeholder).toBe('your answer')
    await $.ui.input({ plugin: 'ledger-pane', key: 'reply', text: 'neither' })
    expect(calls.sql.find(sql => sql.includes(GIVING))).toContain('"action":"replied","detail":"neither","receiver":"s1","isFromPane":true')
    expect(await ui.find({ key: 'reply' })).toBeUndefined()
    expect(seen.submitted).toEqual([])
    await ui.unmount()
  })

  // The batch may have been ended in the terminal while the reply was typed.
  test('a reply typed for a batch that has ended is sent to Claude', async ($, on) => {
    const ledger = waiting()
    lookingAt(on, ledger)
    const seen = promptBox(on)
    ledger.isOn = true
    await start($)
    const ui = await expandedPane($)
    await ui.press({ key: ELSE })
    ledger.isOn = false
    await $.ui.input({ plugin: 'ledger-pane', key: 'reply', text: 'neither' })
    expect(said(seen)).toEqual(['neither'])
    await ui.unmount()
  })

  // Turned on yesterday and forgotten, it would have every agent wait.
  test('a session that starts while answers are held says so', async ($, on) => {
    const ledger = waiting()
    lookingAt(on, ledger)
    ledger.isOn = true
    ledger.kept = ['(a) Up']
    const told = toasts(on)
    await start($)
    expect(told).toEqual(['The ledger holds an answer of yours, in a batch. Press b in /ledger to send it.'])
  })

  // Claude may be about to ask more, and only this session knows that it is not.
  test('a set held for this chat goes once it is complete and no turn runs', async ($, on) => {
    const ledger = waiting('waiting')
    const { clock } = lookingAt(on, ledger)
    const seen = promptBox(on)
    await start($)
    await begin($)
    ledger.held = ['one', 'two']
    ledger.write()
    await clock.advance(3 * LOOK_MS)
    expect(ledger.held).toEqual(['one', 'two'])
    await end($)
    await clock.advance(LOOK_MS)
    expect(said(seen)).toEqual(['waiting+one+two'])
  })

  // The person sends a prompt in the moment the ledger is looked at.
  test('a set held for this chat stays held when a turn begins meanwhile', async ($, on) => {
    const ledger = waiting()
    ledger.held = ['one']
    const { clock } = lookingAt(on, { ...ledger, sqlite: async (sql: string) => {
      if (sql.includes(COMPLETE)) await begin($)
      return ledger.sqlite(sql)
    } } as unknown as ReturnType<typeof waiting>)
    await start($)
    await clock.advance(2 * LOOK_MS)
    expect(ledger.held).toEqual(['one'])
  })

  test('a set held for another chat is left to that one', async ($, on) => {
    const ledger = waiting()
    ledger.held = ['one']
    ledger.asker = 's7'
    const { clock } = lookingAt(on, ledger)
    await start($)
    await clock.advance(2 * LOOK_MS)
    expect(ledger.held).toEqual(['one'])
  })

  /** Sends two answers and ends the turn they begin with `lastWords`; the prompts there are after. */
  const afterTwo = async ($: Engine, on: On, ledger: ReturnType<typeof waiting>, lastWords: string, reason = 'answer') => {
    const { clock } = lookingAt(on, ledger)
    const prompts: { text: string; asUser: boolean }[] = []
    on('prompt.submit', (_$, e) => {
      prompts.push({ text: e.text, asUser: e.origin?.kind === 'plugin' && e.origin.asUser === true })
      return { text: e.text }
    })
    await start($)
    await clock.advance(LOOK_MS)
    expect(prompts).toHaveLength(1)
    await begin($)
    await end($, undefined, lastWords, reason)
    await clock.advance(3 * LOOK_MS)
    return { prompts, clock }
  }

  // Claude has settled one of two answers that came together and said
  // nothing of the other, which the person then took for settled.
  test('Claude is reminded once of what it left open without a word', async ($, on) => {
    const { prompts, clock } = await afterTwo($, on, waiting('one', 'two', 'three'), 'D-B2C3 needs a number from you first.')
    expect(prompts).toHaveLength(2)
    expect(prompts[1]).toEqual({
      text:
        'The person answered these decisions, and they are still open: D-A9Z6 in repo, D-C4D5 in repo. Settle each with ' +
        'mcp__ledger-pane__record_decision if the answer settles it, or tell the person what keeps it open.',
      asUser: false,
    })
    await end($)
    await clock.advance(3 * LOOK_MS)
    expect(prompts).toHaveLength(2)
  })

  for (const [when, given, change, words, reason] of [
    ['the answer was a single one', ['one'], {}, '', 'answer'],
    ['the person stopped the turn', ['one', 'two'], {}, '', 'aborted'],
    ['the turn failed', ['one', 'two'], {}, '', 'error'],
    ['all are settled', ['one', 'two'], { status: 'resolved' }, '', 'answer'],
    ['they were reworded', ['one', 'two'], { edited_at: '2026-12-21T13:00:00.000Z' }, '', 'answer'],
    [
      'another answer is held to each',
      ['one', 'two'],
      { held: JSON.stringify({ action: 'answered', detail: '(b) Down', at: ANSWERED_AT, stands: 1 }) },
      '',
      'answer',
    ],
    ['Claude named them all', ['one', 'two'], {}, 'D-A9Z6 and D-B2C3 wait for the build.', 'answer'],
  ] as const) {
    test(`Claude is not reminded when ${when}`, async ($, on) => {
      const ledger = waiting(...given)
      const rows = ledger.rows()
      // Once they have been sent.
      ledger.rows = () => (ledger.given.length > 0 || ledger.chats.length === 0 ? rows : rows.map(row => JSON.stringify({ ...JSON.parse(row), ...change })))
      const { prompts } = await afterTwo($, on, ledger, words, reason)
      expect(prompts).toHaveLength(1)
    })
  }

  // Claude read the words as the dialog's result, but not which decision
  // holds them, nor that it is open: it is told that once the turn is over.
  for (const [how, result, settles, isTold] of [
    ['words of their own', { answers: {}, response: 'Neither' }, false, true],
    ['words that Claude took as settling it', { answers: {}, response: 'Neither' }, true, false],
    ['words that they had not sent', { answers: {}, response: 'Neither', afkTimeoutMs: 60_000 }, false, false],
    ['a note and no pick', { answers: {}, annotations: { 'Which way?': { notes: 'Neither' } } }, false, true],
    ['a pick', { answers: { 'Which way?': '(a) Up' }, response: 'For now' }, false, false],
    ['nothing', { answers: {} }, false, false],
  ] as const) {
    test(`Claude is ${isTold ? 'asked' : 'not asked'} to settle a question of a dialog answered with ${how}`, async ($, on) => {
      const ledger = waiting()
      let id: string | null = null
      const rows = () => (id === null ? [] : [decisionRow(settles ? 'resolved' : 'open', null, id)])
      const { clock } = lookingAt(on, {
        ...ledger,
        sqlite: (sql: string) => {
          if (sql.includes('INSERT INTO items') && sql.includes('Which way?')) id = /"id":"(D-[0-9A-Z]{4})"/.exec(sql)?.[1] ?? null
          return sql.includes('FROM items\nWHERE kind IN') ? holding(...rows())(sql) : ledger.sqlite(sql)
        },
      })
      const seen = promptBox(on)
      on('tool.call', { tool: 'AskUserQuestion' }, () => ({ result: { questions: [], ...result } }))
      await start($)
      await begin($)
      await $.tool.call({
        tool: 'AskUserQuestion',
        questions: [{ question: 'Which way?', header: 'Way', multiSelect: false, options: [{ label: '(a) Up', description: '' }, { label: '(b) Down', description: '' }] }],
      })
      await clock.advance(LOOK_MS)
      expect(seen.submitted).toEqual([])
      await end($)
      await clock.advance(LOOK_MS)
      expect(id).not.toBeNull()
      expect(seen.submitted.map(one => one.text.includes(`still open: ${id}.`))).toEqual(isTold ? [true] : [])
      // Once, and not as the person's words.
      expect(seen.submitted.some(one => one.asUser === true)).toBe(false)
      await end($)
      await clock.advance(LOOK_MS)
      expect(seen.submitted).toHaveLength(isTold ? 1 : 0)
    })
  }

  /** Two answers sent, and what the prompts after them are. */
  const twoSent = async ($: Engine, on: On, machine: Partial<Machine> = {}) => {
    const ledger = waiting('one', 'two')
    const run = { before: async (_sql: string): Promise<void> => {} }
    const { clock } = lookingAt(on, { ...ledger, sqlite: async (sql: string) => {
      await run.before(sql)
      return ledger.sqlite(sql)
    } } as unknown as ReturnType<typeof waiting>, machine)
    const seen = promptBox(on)
    await start($)
    await clock.advance(LOOK_MS)
    expect(said(seen)).toEqual(['one+two'])
    return { ledger, clock, seen, run }
  }

  // It never saw the questions.
  test('the chat after a `/clear` is not reminded of the last one’s', async ($, on) => {
    let id = 's1'
    const { clock, seen } = await twoSent($, on, { id: () => id })
    await end($)
    await $.session.end({ reason: 'clear', sessionId: 's1' } as Parameters<Engine['session']['end']>[0])
    id = 's2'
    await clock.advance(3 * LOOK_MS)
    expect(seen.submitted).toHaveLength(1)
  })

  test('Claude is not reminded of what it named before a second turn', async ($, on) => {
    const { clock, seen } = await twoSent($, on)
    await end($, undefined, 'D-A9Z6 and D-B2C3 wait for the build.')
    await begin($)
    await end($, undefined, 'It is built.')
    await clock.advance(3 * LOOK_MS)
    expect(seen.submitted).toHaveLength(1)
  })

  // It had come to the end of the turn that they began, and left them open.
  test('Claude is reminded though the turn after was stopped', async ($, on) => {
    const { clock, seen } = await twoSent($, on)
    await end($)
    await begin($)
    await end($, undefined, '', 'aborted')
    await clock.advance(LOOK_MS)
    expect(seen.submitted[1]?.text).toContain('still open: D-A9Z6 in repo, D-B2C3 in repo.')
  })

  // The turn that begins meanwhile may settle them all.
  test('Claude is not reminded while a turn runs, but after it', async ($, on) => {
    const { clock, seen, run } = await twoSent($, on)
    await end($)
    run.before = async sql => {
      if (!sql.includes('FROM topics\nORDER BY')) return
      run.before = async () => {}
      await begin($)
    }
    await clock.advance(3 * LOOK_MS)
    expect(seen.submitted).toHaveLength(1)
    await end($, undefined, 'D-A9Z6 waits.')
    await clock.advance(LOOK_MS)
    expect(seen.submitted[1]?.text).toContain('still open: D-B2C3 in repo.')
  })

  // The person's own words come first, and the reminder is not lost for them.
  test('answers that wait go before the reminder', async ($, on) => {
    const ledger = waiting('one', 'two')
    const { clock } = lookingAt(on, ledger)
    const seen = promptBox(on)
    await start($)
    await clock.advance(LOOK_MS)
    ledger.write('anew')
    await end($)
    await clock.advance(LOOK_MS)
    expect(said(seen)).toEqual(['one+two', 'anew'])
    await end($)
    await clock.advance(LOOK_MS)
    // The first was answered again since, by itself.
    expect(seen.submitted[2]?.text).toContain('still open: D-B2C3 in repo.')
  })

  // The person may type at once in the new chat, and quit in that turn.
  test('what was given in the pane is moved though a turn runs', async ($, on) => {
    let id = 's1'
    const { clock, calls } = lookingAt(on, waiting(), { id: () => id })
    await start($)
    const moved = () => calls.sql.filter(sql => sql.includes('is_from_pane = 1')).length
    await $.session.end({ reason: 'clear', sessionId: 's1' } as Parameters<Engine['session']['end']>[0])
    id = 's2'
    await begin($)
    await clock.advance(LOOK_MS)
    expect(moved()).toBe(1)
    await $.session.end({ reason: 'clear', sessionId: 's2' } as Parameters<Engine['session']['end']>[0])
    id = 's3'
    await $.session.end({ reason: 'prompt_input_exit', sessionId: 's3' } as Parameters<Engine['session']['end']>[0])
    expect(moved()).toBe(2)
  })

  // Some answers wait for the chat under the ID it had before.
  test('answers for a chat and for the one it goes on from go together', async ($, on) => {
    const ledger = waiting('one')
    const { clock } = lookingAt(on, { ...ledger, sqlite: sql => (sql.includes(SEEKING) ? '[{"session_id":"s0"},{"session_id":"s1"}]' : ledger.sqlite(sql)) }, {
      forkedFrom: FORK,
      wentOn: () => wentOnAs('s1'),
    })
    await start($)
    await clock.advance(LOOK_MS)
    expect(ledger.chats[0]).toEqual(['s1', 's0'])
  })

  // The pane stays beside the person, whose next chat is another.
  test('what was given in the pane goes to the chat after a `/clear`', async ($, on) => {
    const ledger = waiting()
    let id = 's1'
    const { clock, calls } = lookingAt(on, ledger, { id: () => id })
    on('prompt.submit', () => ({ drop: 'not now' }))
    await start($)
    const ui = await expandedPane($)
    await ui.press({ key: OPTION_B })
    expect(ledger.given).toEqual(['(b) Down'])
    await $.session.end({ reason: 'clear', sessionId: 's1' } as Parameters<Engine['session']['end']>[0])
    id = 's2'
    await clock.advance(LOOK_MS)
    const moved = calls.sql.filter(sql => sql.includes('is_from_pane = 1'))
    expect(moved).toHaveLength(1)
    expect(moved[0]).toContain('"from":"s1","to":"s2"')
    ledger.write()
    await clock.advance(LOOK_MS)
    expect(calls.sql.filter(sql => sql.includes('is_from_pane = 1'))).toHaveLength(1)
    await ui.unmount()
  })

  // A task a subagent left running ends, and wakes it while the chat is idle.
  test('an answer is sent to an idle chat while a subagent works', async ($, on) => {
    const ledger = waiting()
    const { clock } = lookingAt(on, ledger)
    const seen = promptBox(on)
    await start($)
    await begin($)
    await end($)
    await begin($, 'a-subagent')
    ledger.write('one')
    await clock.advance(LOOK_MS)
    expect(said(seen)).toEqual(['one'])
  })

  test('a subagent that starts and ends does not end the turn the chat is in', async ($, on) => {
    const ledger = waiting('one')
    const { clock } = lookingAt(on, ledger)
    const seen = promptBox(on)
    await start($)
    await begin($)
    await begin($, 'a-subagent')
    await end($, 'a-subagent')
    await clock.advance(3 * LOOK_MS)
    expect(said(seen)).toEqual([])
    await end($)
    await clock.advance(LOOK_MS)
    expect(said(seen)).toEqual(['one'])
  })

  // Another plugin may refuse every prompt, and a try each look would never end.
  test('an answer that does not reach Claude waits again, and is not tried until a turn ends', async ($, on) => {
    const ledger = waiting('one')
    const { clock } = lookingAt(on, ledger)
    let tried = 0
    on('prompt.submit', () => {
      tried += 1
      return { drop: 'not now' }
    })
    await start($)
    await clock.advance(5 * LOOK_MS)
    expect(tried).toBe(1)
    expect([ledger.left, ledger.given]).toEqual([1, ['one']])
    await end($)
    await clock.advance(LOOK_MS)
    expect(tried).toBe(2)
  })

  // `claude -p` in a script must do what it was asked and end. An open pane has
  // it look at the ledger all the same.
  test('a session run by a script is sent no answer', async ($, on) => {
    const ledger = waiting('one')
    const { clock } = lookingAt(on, ledger, {}, { isUp: true, painted: [] })
    const seen = promptBox(on)
    await $.session.start({ cwd: ROOT, surface: 'terminal', isInteractive: false })
    await clock.advance(3 * LOOK_MS)
    expect([seen.submitted, ledger.chats]).toEqual([[], []])
  })

  // Every session looks every two seconds for as long as it is open.
  test('a look that finds nothing changed runs nothing', async ($, on) => {
    const { clock, calls } = lookingAt(on, waiting())
    await start($)
    await clock.advance(LOOK_MS)
    const ran = [calls.sql.length, calls.searched.length]
    await clock.advance(30 * LOOK_MS)
    expect([calls.sql.length, calls.searched.length]).toEqual(ran)
  })

  // Claude Code may go on with a chat under a new ID. A fork the person made
  // looks the same from its own side, but the chat it came from lives on.
  test('a chat is sent the answers of the one it goes on from, and a fork is not', async ($, on) => {
    const ledger = waiting('one')
    ledger.asker = 's0'
    let went = wentOnAs('another')
    const { clock } = lookingAt(on, ledger, { forkedFrom: FORK, wentOn: () => went })
    const seen = promptBox(on)
    await start($)
    await clock.advance(LOOK_MS)
    expect(ledger.chats).toEqual([])
    // Its transcript may be written late, so it is asked again after a turn.
    went = wentOnAs('s1')
    await end($)
    await clock.advance(LOOK_MS)
    expect([ledger.chats, said(seen)]).toEqual([[['s0']], ['one']])
  })

  // A chat may be carried on more than once, each time from the last.
  test('a chat is sent the answers of the first it goes on from by way of another', async ($, on) => {
    const ledger = waiting('one')
    ledger.asker = 's8'
    const from: Record<string, string> = { s1: 's9', s9: 's8' }
    const to: Record<string, string> = { s8: 's9', s9: 's1' }
    const { clock } = lookingAt(on, ledger, {
      forkedFrom: async id => (id in from ? FORK.replace('"id":"s0"', `"id":"${from[id]}"`) : ''),
      wentOn: id => wentOnAs(to[id] ?? 'none'),
    })
    await start($)
    await clock.advance(LOOK_MS)
    expect(ledger.chats).toEqual([['s8']])
  })

  // An answer may wait for good for a chat that is never opened again, and a
  // search reads transcripts, which grow long.
  test('transcripts are not searched at each change of the ledger', async ($, on) => {
    const ledger = waiting('one')
    ledger.asker = 'gone'
    const { clock, calls } = lookingAt(on, ledger)
    await start($)
    await clock.advance(LOOK_MS)
    const searched = calls.searched.length
    expect(searched).toBeGreaterThan(0)
    for (let at = 0; at < 5; at += 1) {
      ledger.write()
      await clock.advance(LOOK_MS)
    }
    expect(calls.searched.length).toBe(searched)
  })

  // The person cleared the chat in the moment its answer was taken.
  test('an answer is not sent to the chat a `/clear` made meanwhile', async ($, on) => {
    const ledger = waiting('one')
    let id = 's1'
    const { clock } = lookingAt(on, { ...ledger, sqlite: sql => {
      if (sql.includes(TAKING)) id = 's2'
      return ledger.sqlite(sql)
    } }, { id: () => id })
    const seen = promptBox(on)
    await start($)
    await clock.advance(3 * LOOK_MS)
    expect([seen.submitted, ledger.given]).toEqual([[], ['one']])
  })

  /** A prompt box that takes a prompt only once let, as one does while a turn runs. */
  const busyBox = (on: On) => {
    const box = { entered: [] as string[], let: () => {} }
    const idle = new Promise<void>(resolve => {
      box.let = resolve
    })
    on('prompt.submit', async (_$, e) => {
      await idle
      box.entered.push(e.text)
      return { text: e.text }
    })
    return box
  }

  // The person sent a prompt in the moment the answer was taken, and it waits
  // out their turn: the open pane must go on showing what others write.
  test('while an answer waits to go in, the ledger is still looked at', async ($, on) => {
    const { clock, calls } = lookingAt(on, waiting('one'))
    busyBox(on)
    await start($)
    await clock.advance(LOOK_MS)
    const looked = calls.looked
    await clock.advance(5 * LOOK_MS)
    expect(calls.looked).toBeGreaterThan(looked + 4)
  })

  // Closing the terminal in that moment must not lose what the person said.
  test('an answer that has not gone in when the session ends is left waiting', async ($, on) => {
    const ledger = waiting('one')
    const { clock } = lookingAt(on, ledger)
    busyBox(on)
    await start($)
    await clock.advance(LOOK_MS)
    expect(ledger.given).toEqual([])
    // It goes in all the same after a `/clear`, and must not be sent twice.
    await $.session.end({ reason: 'clear', sessionId: 's1' } as Parameters<Engine['session']['end']>[0])
    expect(ledger.given).toEqual([])
    await $.session.end({ reason: 'prompt_input_exit', sessionId: 's1' } as Parameters<Engine['session']['end']>[0])
    expect(ledger.given).toEqual(['one'])
  })

  // The pane's own answers are sent the same way, and neither must be taken
  // for sent with the other.
  test('an option pressed while an answer waits to go in does not lose that one', async ($, on) => {
    const ledger = waiting('one')
    const { clock } = lookingAt(on, ledger)
    on('prompt.submit', async (_$, e) => (e.text.includes('Answer: one') ? new Promise<never>(() => {}) : { text: e.text }))
    await start($)
    await clock.advance(LOOK_MS)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: ITEM })
    // It waits for the one under way, but not for long.
    const pressed = ui.press({ key: OPTION_B })
    await clock.advance(LOOK_MS)
    await pressed
    await $.session.end({ reason: 'prompt_input_exit', sessionId: 's1' } as Parameters<Engine['session']['end']>[0])
    expect(ledger.given).toEqual(['one', '(b) Down'])
    await ui.unmount()
  })

  // An idle chat has no turn to end, so nothing else would ever set it going.
  test('a read that fails is no reason to hold an answer back', async ($, on) => {
    const ledger = waiting('one')
    const { clock } = lookingAt(on, ledger)
    const seen = promptBox(on)
    await start($)
    ledger.fails = 'FROM items\nWHERE kind IN'
    await clock.advance(2 * LOOK_MS)
    expect(seen.submitted).toEqual([])
    ledger.fails = null
    await clock.advance(LOOK_MS)
    expect(said(seen)).toEqual(['one'])
  })

  // The ledger is busy as the answer is put back: it must not stay marked told.
  test('an answer that cannot be left waiting is left so by a later look', async ($, on) => {
    const ledger = waiting('one')
    const { clock } = lookingAt(on, ledger)
    on('prompt.submit', () => ({ drop: 'not now' }))
    ledger.fails = LEAVING
    await start($)
    await clock.advance(2 * LOOK_MS)
    expect(ledger.given).toEqual([])
    ledger.fails = null
    await clock.advance(LOOK_MS)
    expect(ledger.given).toEqual(['one'])
  })

  // An interrupted turn can be over before the changes are marked told.
  test('a turn that ends at once does not hold back the next answer', async ($, on) => {
    const ledger = waiting('one')
    const clock = mock.clock(on)
    on('turn.start', (_$, e) => ({ turnId: e.turnId }))
    on('turn.complete', (_$, e) => ({ text: e.answer }))
    world(
      on,
      async sql => {
        if (sql.includes('SELECT seq, at, item_id')) return reopened(sql)
        if (sql.includes('UPDATE events SET delivered = 1')) {
          await begin($)
          await end($)
        }
        return ledger.sqlite(sql)
      },
      undefined, undefined, undefined, { files: {}, stat: ledger.stat },
    )
    const seen = promptBox(on)
    await start($)
    await clock.advance(LOOK_MS)
    ledger.write('two')
    await clock.advance(3 * LOOK_MS)
    expect(seen.submitted).toHaveLength(2)
    expect(seen.submitted[0]?.text).toContain('Answer: one\n\n')
    expect(seen.submitted[0]?.text).toContain('reopened')
  })

  // The desktop app is not attached anew when the plugin is loaded again.
  test('a session that a client draws is a person’s from its start', async ($, on) => {
    const ledger = waiting('one')
    const { clock } = lookingAt(on, ledger, { surfaces: ['desktop'] })
    const seen = promptBox(on)
    await $.session.start({ cwd: ROOT, surface: 'terminal', isInteractive: false })
    await clock.advance(LOOK_MS)
    expect(said(seen)).toEqual(['one'])
  })

  // `/clear` gives the chat a new ID, and what was asked before it is another's.
  test('answers are sought for the chat’s ID as it is now', async ($, on) => {
    let id = 's1'
    const ledger = waiting()
    const { clock } = lookingAt(on, ledger, { id: () => id })
    await start($)
    await clock.advance(LOOK_MS)
    id = 's2'
    ledger.asker = 's2'
    ledger.given.push('one')
    await clock.advance(LOOK_MS)
    expect(ledger.chats).toEqual([['s2']])
  })

  /** The reopening of the decision that Claude has not been told of, where a script reads such, and else what `ledger` gives. */
  const reopened = (sql: string, ledger = waiting()): string | null =>
    sql.includes('SELECT seq, at, item_id')
      ? '[{"seq":7,"at":"2026-12-21T12:00:00.000Z","tracker":"","item_id":"D-A9Z6","title":"Which way?","action":"reopened","detail":null}]'
      : ledger.sqlite(sql)
  // What only the script marking changes as told holds.
  const TOLD = '"read":['

  // Claude settled the decision, and the person reopened it before answering:
  // told only the answer, Claude reads that a decision it closed is open.
  test('an answer tells Claude the changes it has not heard of, then marks them told', async ($, on) => {
    const ledger = waiting()
    const calls = world(on, sql => reopened(sql, ledger))
    const seen = promptBox(on)
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: ITEM })
    await ui.press({ key: OPTION_B })

    expect(seen.submitted[0]?.text).toMatch(
      /Answer: \(b\) Down\n\nSince your last turn, the person changed the decision ledger:\n- reopened D-A9Z6$/,
    )
    // Only the changes read, since the person may make another meanwhile.
    expect(calls.sql.find(sql => sql.includes(TOLD))).toContain('"read":[{"seq":7,"itemId":"D-A9Z6","action":"reopened"')
    await ui.unmount()
  })

  // Marked told by an answer Claude never got, the change would be lost.
  test('an answer a hook drops leaves the changes to be told', async ($, on) => {
    const ledger = waiting()
    const calls = world(on, sql => reopened(sql, ledger))
    on('prompt.submit', () => ({ drop: 'blocked by a hook' }))
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: ITEM })
    await ui.press({ key: OPTION_B })

    expect(calls.sql.some(sql => sql.includes('SELECT seq, at, item_id'))).toBe(true)
    expect(calls.sql.some(sql => sql.includes(TOLD))).toBe(false)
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

  // The options beneath a long reply must stay within reach.
  test('a long reply is cut, and the options stay', async ($, on) => {
    const reply = JSON.stringify({ action: 'replied', detail: 'x\n'.repeat(20_000), at: ANSWERED_AT })
    world(on, holding(decisionRow('open', reply)))
    promptBox(on)
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: ITEM })

    expect(await ui.find({ type: 'Text', text: '  … cut here: 19000 more lines' })).toBeDefined()
    expect(await ui.find({ type: 'Button', text: /Something else/ })).toBeDefined()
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

  // Claude may ask with no choices to offer, and the person must be able to
  // answer that too.
  test('a question without options is answered with a reply', async ($, on) => {
    const row = JSON.parse(decisionRow('open', `{"action":"replied","detail":"sideways","at":"${ANSWERED_AT}"}`)) as object
    world(on, holding(JSON.stringify({ ...row, options: '[]' })))
    const seen = promptBox(on)
    await start($)
    const ui = await openPane($)
    await ui.press({ key: ITEM })
    await ui.press({ key: ITEM })
    expect((await ui.findAll({ type: 'Text', text: 'Answered with a reply, Dec 5 · awaiting Claude' })).length).toBe(1)
    await ui.press({ key: ELSE })

    expect(seen.filled[0]?.text).toContain('Question: Which way?\nAnswer: ')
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

  /** Types `/ledger` with these words. */
  const typed = ($: Engine, args: string) =>
    $.command.run({ command: 'ledger', args, origin: { kind: 'composer' }, presentation: { isFullscreen: false, columns: 80 } } as Parameters<Engine['command']['run']>[0])

  // On a phone there is no pane. Claude has the decisions already, and would
  // pay for the text with every turn.
  test('/ledger decisions prints them for the person alone, and opens no pane', async ($, on) => {
    const pane: PaneSurface = { isUp: false, painted: [] }
    world(on, holding(decisionRow('open')), undefined, undefined, pane)
    await start($)
    const said = await typed($, 'decisions')
    expect(said.text).toContain('**D-A9Z6** · Which way?')
    expect(said.text).toContain('D-A9Z6: 1')
    expect(said.isTextDisplayOnly).toBe(true)
    expect(pane.isUp).toBe(false)
  })

  test('/ledger decisions says why it can list none', async ($, on) => {
    world(on, () => null)
    await start($)
    expect((await typed($, 'decisions')).text).toMatch(/unavailable/)
  })

  // The number is the person's, by what they were shown; Claude lists options
  // without one.
  test('a number typed for one is recorded as that option, and Claude is told which it is', async ($, on) => {
    const calls = world(on, sql => (sql.includes(LOGGED) ? '[{"item_id":"D-A9Z6"}]' : holding(decisionRow('open'))(sql)))
    const submitted: string[] = []
    on('prompt.submit', (_$, e) => {
      submitted.push((e.context ?? []).join('\n'))
      return { text: e.text }
    })
    await start($)
    // Another session's message answers nothing in the person's name.
    await $.prompt.submit({ text: 'D-A9Z6: 1', origin: { kind: 'peer' }, wait: true })
    expect(calls.sql.some(sql => sql.includes(LOGGED))).toBe(false)
    await $.prompt.submit({ text: 'D-A9Z6: 2', origin: { kind: 'bridge' }, wait: true })
    expect(calls.sql.find(sql => sql.includes(LOGGED))).toContain('"action":"answered","detail":"(b) Down"')
    expect(submitted.join()).toContain('they chose "(b) Down"')
  })

  // The task that a worker is started with has the origin of typed text, and
  // could approve something in the person's name.
  for (const [what, text] of [
    ['a number', 'D-A9Z6: 1'],
    ['a drafted reply', 'From the ledger pane: answering D-A9Z6 in repo › Unsorted › S-0001 "Oct 25", still open.\nQuestion: Which way?\nAnswer: sideways'],
  ] as const) {
    test(`what a worker is started with is not the person's answer, until they have come: ${what}`, async ($, on) => {
      on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
      const env = { CLAUDE_JOB_DIR: '/home/pat/.claude/jobs/3f0c12ab' }
      const calls = world(on, sql => (sql.includes(LOGGED) ? '[{"item_id":"D-A9Z6"}]' : holding(decisionRow('open'))(sql)), undefined, undefined, undefined, { files: {}, env })
      const submitted: string[] = []
      on('prompt.submit', (_$, e) => {
        submitted.push((e.context ?? []).join('\n'))
        return { text: e.text }
      })
      await start($)
      const logged = () => calls.sql.filter(sql => sql.includes(LOGGED))
      for (const kind of ['composer', 'sdk'] as const) await $.prompt.submit({ text, origin: { kind }, wait: true })
      expect(logged()).toEqual([])
      expect(submitted.join()).not.toContain('they chose')
      // What is typed there shows in the prompt box first.
      await $.prompt.edit({ origin: { kind: 'composer' }, text: '', cursor: 0, start: 0, end: 0, inputText: text } as never)
      await $.prompt.submit({ text, origin: { kind: 'composer' }, wait: true })
      expect(logged()).toHaveLength(1)
    })
  }

  // `claude -p` and an SDK session are started by whatever runs them: a script,
  // another agent. Their prompts are the person's only where a person is at the chat.
  const IN_EDITOR = { CLAUDE_CODE_ENTRYPOINT: 'sdk-ts', CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS: '1' }
  for (const [what, text] of [
    ['a number', 'D-A9Z6: 1'],
    ['a drafted reply', 'From the ledger pane: answering D-A9Z6 in repo › Unsorted › S-0001 "Oct 25", still open.\nQuestion: Which way?\nAnswer: sideways'],
  ] as const) {
    for (const [where, env, count] of [
      ['a claude -p run', { CLAUDE_CODE_ENTRYPOINT: 'sdk-cli' }, 0],
      ['an SDK program’s session', { CLAUDE_CODE_ENTRYPOINT: 'sdk-ts' }, 0],
      ['a claude -p run from an editor chat’s own shell', { ...IN_EDITOR, CLAUDE_CODE_CHILD_SESSION: '1' }, 0],
      ['a chat through an editor’s adapter', IN_EDITOR, 1],
    ] as const) {
      test(`what ${where} is sent is ${count === 0 ? 'not ' : ''}the person's answer: ${what}`, async ($, on) => {
        const calls = world(on, sql => (sql.includes(LOGGED) ? '[{"item_id":"D-A9Z6"}]' : holding(decisionRow('open'))(sql)), undefined, undefined, undefined, { files: {}, env })
        const submitted: string[] = []
        on('prompt.submit', (_$, e) => {
          submitted.push((e.context ?? []).join('\n'))
          return { text: e.text }
        })
        await $.session.start({ cwd: ROOT, surface: null, isInteractive: false })
        await $.prompt.submit({ text, origin: { kind: 'sdk' }, wait: true })
        expect(submitted).toHaveLength(1)
        expect(calls.sql.filter(sql => sql.includes(LOGGED))).toHaveLength(count)
        if (count === 0) expect(submitted.join()).not.toContain('they chose')
      })
    }
  }

  test('what is sent counts as the person’s once a desktop app has attached', async ($, on) => {
    const calls = world(on, sql => (sql.includes(LOGGED) ? '[{"item_id":"D-A9Z6"}]' : holding(decisionRow('open'))(sql)))
    on('prompt.submit', (_$, e) => ({ text: e.text }))
    await $.session.start({ cwd: ROOT, surface: null, isInteractive: false })
    const answers = () => $.prompt.submit({ text: 'D-A9Z6: 1', origin: { kind: 'sdk' }, wait: true })
    const logged = () => calls.sql.filter(sql => sql.includes(LOGGED))
    await answers()
    expect(logged()).toEqual([])
    await $.session.attach({ surface: 'desktop', clientId: 'desktop-2' })
    await answers()
    expect(logged()).toHaveLength(1)
  })

  // The phone draws nothing there, so it does not show as attached.
  for (const kind of ['bridge', 'slack-ping'] as const) {
    test(`a message from afar is the person's in a session with nothing attached, and a program's after it is not: ${kind}`, async ($, on) => {
      const calls = world(on, sql => (sql.includes(LOGGED) ? '[{"item_id":"D-A9Z6"}]' : holding(decisionRow('open'))(sql)))
      on('prompt.submit', (_$, e) => ({ text: e.text }))
      await $.session.start({ cwd: ROOT, surface: null, isInteractive: false })
      const logged = () => calls.sql.filter(sql => sql.includes(LOGGED))
      await $.prompt.submit({ text: 'D-A9Z6: 2', origin: { kind }, wait: true })
      expect(logged()).toHaveLength(1)
      await $.prompt.submit({ text: 'D-A9Z6: 1', origin: { kind: 'sdk' }, wait: true })
      expect(logged()).toHaveLength(1)
    })
  }

  // Only a person recalls an entry of the history; a prefill may be a program's text.
  for (const [kind, count] of [['history', 1], ['engine', 0], ['clear', 0]] as const) {
    test(`a prompt box that ${kind} changed ${count === 1 ? 'shows' : 'does not show'} the person in a chat in the background`, async ($, on) => {
      on('prompt.change', (_$, e) => ({ text: e.text, cursor: e.cursor }) as never)
      const env = { CLAUDE_JOB_DIR: '/home/pat/.claude/jobs/3f0c12ab' }
      const calls = world(on, sql => (sql.includes(LOGGED) ? '[{"item_id":"D-A9Z6"}]' : holding(decisionRow('open'))(sql)), undefined, undefined, undefined, { files: {}, env })
      on('prompt.submit', (_$, e) => ({ text: e.text }))
      await start($)
      await $.prompt.change({ origin: { kind }, text: 'D-A9Z6: 1', cursor: 9 } as never)
      await $.prompt.submit({ text: 'D-A9Z6: 1', origin: { kind: 'composer' }, wait: true })
      expect(calls.sql.filter(sql => sql.includes(LOGGED))).toHaveLength(count)
    })
  }

  // foreman tells a worker more by stopping it and starting it anew under the
  // same ID, where the sign of its earlier process may still lie.
  for (const [what, signed, now, count] of [
    ['of another process', { process: '4710' }, PROCESS, 0],
    ['of an older plugin, which names no process', {}, PROCESS, 0],
    ['of another process, where its own is not named', { process: '4710' }, null, 0],
    ['that names no process, where its own is not named', { process: null }, null, 0],
    ['of another process, where its own cannot be asked for', { process: '4710' }, '', 0],
    ['of this very process', { process: PROCESS }, PROCESS, 1],
  ] as const) {
    test(`a sign ${what} ${count === 0 ? 'does not make' : 'makes'} what a worker is told the person's answer`, async ($, on) => {
      const clock = mock.clock(on)
      const env = { CLAUDE_JOB_DIR: '/home/pat/.claude/jobs/3f0c12ab' }
      const files = { '/home/pat/.claude/ledger-pane/chats/s1.json': JSON.stringify({ project: ROOT, at: clock.now(), used: 1, lastTurn: 1, attended: true, ...signed }) }
      const calls = world(on, sql => (sql.includes(LOGGED) ? '[{"item_id":"D-A9Z6"}]' : holding(decisionRow('open'))(sql)), undefined, undefined, undefined, { files, env, process: () => now })
      on('prompt.submit', (_$, e) => ({ text: e.text }))
      await start($)
      expect(calls.offered).toContain('/ledger')
      await $.prompt.submit({ text: 'D-A9Z6: 1', origin: { kind: 'composer' }, wait: true })
      expect(calls.sql.filter(sql => sql.includes(LOGGED))).toHaveLength(count)
    })
  }

  test('a key pressed while a worker sees to what it was started with does not make that the person’s answer', async ($, on) => {
    const clock = mock.clock(on)
    on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
    const env = { CLAUDE_JOB_DIR: '/home/pat/.claude/jobs/3f0c12ab' }
    let go = (): void => undefined
    let held: Promise<void> | null = null
    const rows = holding(decisionRow('open'))
    const calls = world(on, async sql => {
      await held
      return sql.includes(LOGGED) ? '[{"item_id":"D-A9Z6"}]' : rows(sql)
    }, undefined, undefined, undefined, { files: {}, env })
    on('prompt.submit', (_$, e) => ({ text: e.text }))
    await start($)
    held = new Promise(done => (go = done))
    const sent = $.prompt.submit({ text: 'D-A9Z6: 1', origin: { kind: 'composer' }, wait: true })
    await clock.settle()
    await $.prompt.edit({ origin: { kind: 'composer' }, text: '', cursor: 0, start: 0, end: 0, inputText: 'a' } as never)
    held = null
    go()
    await sent
    const logged = () => calls.sql.filter(sql => sql.includes(LOGGED))
    expect(logged()).toEqual([])
    // The key did show the person: what is sent from here on is theirs.
    await $.prompt.submit({ text: 'D-A9Z6: 1', origin: { kind: 'composer' }, wait: true })
    expect(logged()).toHaveLength(1)
  })

  for (const kind of ['bridge', 'slack-ping'] as const) {
    test(`the first message to a chat in the background may be the person's answer: ${kind}`, async ($, on) => {
      const env = { CLAUDE_JOB_DIR: '/home/pat/.claude/jobs/3f0c12ab' }
      const calls = world(on, sql => (sql.includes(LOGGED) ? '[{"item_id":"D-A9Z6"}]' : holding(decisionRow('open'))(sql)), undefined, undefined, undefined, { files: {}, env })
      on('prompt.submit', (_$, e) => ({ text: e.text }))
      await start($)
      await $.prompt.submit({ text: 'D-A9Z6: 2', origin: { kind }, wait: true })
      expect(calls.sql.filter(sql => sql.includes(LOGGED))).toHaveLength(1)
    })
  }

  test('where one of several cannot be written, Claude is told of it, and of the others', async ($, on) => {
    const rows = holding(decisionRow('open'), decisionRow('open', null, 'D-B9Z6'), decisionRow('open', null, 'D-C9Z6'))
    world(on, sql => (!sql.includes(LOGGED) ? rows(sql) : sql.includes('D-B9Z6') ? null : '[{"item_id":"x"}]'))
    const submitted: string[] = []
    on('prompt.submit', (_$, e) => {
      submitted.push((e.context ?? []).join('\n'))
      return { text: e.text }
    })
    await start($)
    await $.prompt.submit({ text: 'D-A9Z6: 1\nD-B9Z6: 2\nD-C9Z6: 2', origin: { kind: 'bridge' }, wait: true })
    expect(submitted.join()).toContain('D-A9Z6 "Which way?": they chose "(a) Up"')
    expect(submitted.join()).toContain('D-B9Z6: their answer could not be recorded. What they answered: "(b) Down"')
    expect(submitted.join()).toContain('D-C9Z6 "Which way?": they chose "(b) Down"')
  })

  test('one that the ledger does not take is not told as chosen', async ($, on) => {
    world(on, sql => (sql.includes(LOGGED) ? '[]' : holding(decisionRow('open'))(sql)))
    const submitted: string[] = []
    on('prompt.submit', (_$, e) => {
      submitted.push((e.context ?? []).join('\n'))
      return { text: e.text }
    })
    await start($)
    await $.prompt.submit({ text: 'D-A9Z6: 2', origin: { kind: 'bridge' }, wait: true })
    expect(submitted.join()).toContain('not recorded')
    expect(submitted.join()).not.toContain('they chose')
  })

  // As after a reload of the plugins: the list is still in the chat, and what it said is not known.
  test('a number for one that was ever reworded, and not listed since the start, is not recorded', async ($, on) => {
    const calls = world(on, holding(decisionRow('open').replace(/}$/, ',"edited_at":"2026-12-31T12:00:00.000Z"}')))
    const submitted: string[] = []
    on('prompt.submit', (_$, e) => {
      submitted.push((e.context ?? []).join('\n'))
      return { text: e.text }
    })
    await start($)
    await $.prompt.submit({ text: 'D-A9Z6: 2 but keep the old one', origin: { kind: 'bridge' }, wait: true })
    expect(calls.sql.some(sql => sql.includes(LOGGED))).toBe(false)
    expect(submitted.join()).toContain('2 is "(b) Down". If you showed them these since')
    // Sent while Claude works, it was written before what Claude ends its turn with.
    expect(submitted.at(-1)).not.toContain('while you worked')
    await $.prompt.submit({ text: 'D-A9Z6: 2', turnId: 't1', origin: { kind: 'bridge' }, wait: true } as Parameters<Engine['prompt']['submit']>[0])
    expect(submitted.at(-1)).toContain('They wrote it while you worked')
    // However often, until the options of now are printed: what Claude showed them meanwhile is not known.
    await $.prompt.submit({ text: 'D-A9Z6: 2', origin: { kind: 'bridge' }, wait: true })
    expect(calls.sql.some(sql => sql.includes(LOGGED))).toBe(false)
    await typed($, 'decisions')
    await $.prompt.submit({ text: 'D-A9Z6: 2', origin: { kind: 'bridge' }, wait: true })
    expect(calls.sql.some(sql => sql.includes(LOGGED))).toBe(true)
  })

  test('a number typed for one that was reworded since it was listed is not recorded', async ($, on) => {
    let editedAt: string | null = null
    const calls = world(on, sql => holding(decisionRow('open').replace(/}$/, `,"edited_at":${JSON.stringify(editedAt)}}`))(sql))
    const submitted: string[] = []
    on('prompt.submit', (_$, e) => {
      submitted.push((e.context ?? []).join('\n'))
      return { text: e.text }
    })
    await start($)
    await typed($, 'decisions')
    editedAt = '2026-12-31T12:00:00.000Z'
    await $.prompt.submit({ text: 'D-A9Z6: 2', origin: { kind: 'bridge' }, wait: true })
    expect(calls.sql.some(sql => sql.includes(LOGGED))).toBe(false)
    expect(submitted.join()).toContain('ask them again')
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

describe('commands the person configures', () => {
  const SETTINGS_PATH = '/home/pat/.claude/ledger-pane/trackers.json'
  /** Settings for a tracker `made` asked by ID, with both commands. */
  const SETTINGS = JSON.stringify({
    made: {
      status: { run: ['trk', 'status', '{id}'], title: 'title', state: 'state', closed: ['done'] },
      content: ['trk', 'show', '{id}'],
    },
  })
  /** A closed pane, for the tests that do not look at it. */
  const closedPane = (): PaneSurface => ({ isUp: false, painted: [] })

  /** What a script was given: the JSON object `store.ts` puts its values in. */
  const valuesOf = (sql: string): Readonly<Record<string, unknown>> => {
    const found = /'(\{(?:[^']|'')*\})'/.exec(sql)?.[1] ?? '{}'
    return JSON.parse(found.replace(/''/g, "'")) as Readonly<Record<string, unknown>>
  }

  /**
   * A database holding the test session and `rows`, on which a refresh's
   * scripts take effect as `integration/` shows they do, so a test sees what
   * the pane then draws.
   */
  const holding = (rows: Readonly<Record<string, unknown>>[]) => {
    let held = rows
    return (sql: string): string => {
      if (isItemsLoad(sql)) return JSON.stringify(held)
      if (sql.includes('SELECT id FROM items')) {
        const { tracker } = valuesOf(sql)
        return JSON.stringify(held.filter(row => row.tracker === tracker).map(row => ({ id: row.id })))
      }
      if (sql.includes('"states":')) {
        const { tracker, now, states } = valuesOf(sql) as { tracker: string; now: string; states: { id: string; title: string | null; status: string; isOpen: boolean }[] }
        held = held.map(row => {
          const state = states.find(one => row.tracker === tracker && row.id === one.id)
          return state === undefined
            ? row
            : { ...row, title: state.title ?? row.title, status: state.status, reported_at: now, checked_at: now, settled_at: state.isOpen ? null : now }
        })
      }
      if (sql.includes('"keys":')) {
        const { now, keys } = valuesOf(sql) as { now: string; keys: { tracker: string; id: string }[] }
        held = held.map(row => (keys.some(key => key.tracker === row.tracker && key.id === row.id) ? { ...row, checked_at: now } : row))
      }
      return unasked(sql)
    }
  }

  /** What `trk status` prints of a ticket in `state`. */
  const status = (state: string, title = 'Fix login') => ({ stdout: JSON.stringify({ title, state }) })
  const keyOf = (id: string, tracker = 'made') => JSON.stringify({ row: 'item', project: ROOT, tracker, id })

  // A tracker takes seconds to answer: the pane must be there to use
  // meanwhile, and show the answer without being opened again.
  test('the pane is drawn first, then shows what the tracker says', async ($, on) => {
    const clock = mock.clock(on)
    let answer = (_: { stdout: string }): void => undefined
    const pane = closedPane()
    const trk = () => new Promise<{ stdout: string }>(resolve => (answer = resolve))
    const calls = world(on, holding([ticketRow('made', 'X-1')]), undefined, undefined, pane, { files: { [SETTINGS_PATH]: SETTINGS }, trk })
    await start($)

    const ui = await openPane($)
    await clock.settle()
    expect(pane.painted).toHaveLength(1)
    expect((await ui.find({ key: keyOf('X-1') }))?.text).toMatch(/Fix login \[In Progress, as of Dec 21\]/)
    expect(calls.trk).toEqual([{ argv: ['trk', 'status', 'X-1'], cwd: '/home/pat' }])

    answer(status('Doing', 'Fix the login'))
    await clock.settle()
    expect((await ui.find({ key: keyOf('X-1') }))?.text).toMatch(/● made X-1 Fix the login \[Doing\]/)
    await ui.unmount()
  })

  // Claude acts on the status it is told, so it waits for the tracker; a
  // list with no tickets in it has nothing to wait for.
  test('query_ledger waits for the refresh, but not for decisions', async ($, on) => {
    const calls = world(on, holding([ticketRow('made', 'X-1')]), undefined, undefined, closedPane(), {
      files: { [SETTINGS_PATH]: SETTINGS },
      trk: async () => status('Done'),
    })
    await start($)

    await callQuery($, { kind: 'decision' })
    expect((await callQuery($, { kind: 'epic' })).deny).toBeDefined()
    expect((await callQuery($, { id: 'X-1' })).deny).toBeUndefined()
    expect(calls.trk).toEqual([])
    const answer = await callQuery($, { status: 'all' })
    expect(answer.result).toBe('This session (in no topic): 0 open, 1 closed\nmade X-1  ticket  closed  Fix login (Done)')
    // Closed now, and lately checked: nothing more to ask.
    await callQuery($, {})
    expect(calls.trk).toHaveLength(1)
  })

  // A failed login looks the same as a missing ticket: neither may settle a
  // ticket, and the day says the status is an old one.
  test('a failure keeps the status, with its day', async ($, on) => {
    const failures = [{ exitCode: 1, stderr: 'not logged in' }, { stdout: 'not JSON' }, { stdout: '{}' }]
    const rows = failures.map((_, at) => ticketRow('made', `X-${at}`, { reported_at: ticketRow('', '').reported_at, checked_at: ticketRow('', '').reported_at }))
    const calls = world(on, holding(rows), undefined, undefined, closedPane(), {
      files: { [SETTINGS_PATH]: SETTINGS },
      trk: async argv => failures[Number(argv[2]?.slice(2))] ?? {},
    })
    await start($)

    const lines = String((await callQuery($, {})).result).split('\n')
    expect(calls.trk).toHaveLength(3)
    expect(lines).toHaveLength(4)
    for (const line of lines.slice(1)) expect(line).toMatch(/ticket  open  Fix login \(In Progress, as of Dec 21\)$/)
    expect(calls.sql.some(sql => sql.includes('"states":'))).toBe(false)
  })

  // One tracker that hangs must cost one limit, not one per ticket, and
  // must not hold back bd or another tracker.
  test('a tracker that never answers is given up on', async ($, on) => {
    const clock = mock.clock(on)
    const other = { status: { run: ['trk', 'other', '{id}'], state: 'state', closed: [] } }
    const rows = [...Array.from({ length: 6 }, (_, at) => ticketRow('made', `X-${at}`)), ticketRow('other', 'Y-1'), ticketRow('bd', 'ws-a')]
    const calls = world(on, holding(rows), () => '[{"id":"ws-a","title":"A bead","status":"blocked"}]', undefined, closedPane(), {
      files: { [SETTINGS_PATH]: JSON.stringify({ ...JSON.parse(SETTINGS), other }) },
      trk: async argv => {
        if (argv[1] === 'other') return status('Review')
        await clock.sleep(15_000)
        return { deny: 'timed out' }
      },
    })
    await start($)

    const asked = callQuery($, {})
    await clock.settle()
    expect(calls.trk).toHaveLength(4)
    await clock.advance(15_000)
    const text = String((await asked).result)
    expect(calls.trk.filter(call => call.argv[1] === 'status')).toHaveLength(4)
    expect(text).toContain('This session (in no topic): 8 open')
    expect(text).toContain('other Y-1  ticket  open  Fix login (Review)')
    expect(text).toContain('ws-a  bead  blocked  A bead')

    // The two never asked count as checked too, or this would wait again.
    await callQuery($, {})
    expect(calls.trk.filter(call => call.argv[1] === 'status')).toHaveLength(4)
  })

  // bd failing is no reason not to ask the others.
  test('bd failing leaves the other trackers refreshed', async ($, on) => {
    world(on, holding([ticketRow('made', 'X-1'), ticketRow('bd', 'ws-a')]), () => 'Error', undefined, closedPane(), {
      files: { [SETTINGS_PATH]: SETTINGS },
      trk: async () => status('Doing'),
    })
    await start($)

    const text = String((await callQuery($, {})).result)
    expect(text).toContain('made X-1  ticket  open  Fix login (Doing)')
    expect(text).toMatch(/Warning: bead statuses may be stale/)
  })

  // Each answer is read back as it comes, and a read may be slow: one begun
  // before a later write must not put back what that write changed.
  test('a slow read does not undo a later one', async ($, on) => {
    const clock = mock.clock(on)
    const held = holding([ticketRow('made', 'X-1'), ticketRow('made', 'X-2')])
    let slowReads = 0
    const sqlite = async (sql: string): Promise<string> => {
      const answer = held(sql)
      if (isItemsLoad(sql) && answer.includes('"First done"') && !answer.includes('"Second done"')) {
        slowReads += 1
        await clock.sleep(5_000)
      }
      return answer
    }
    world(on, sqlite, undefined, undefined, closedPane(), {
      files: { [SETTINGS_PATH]: SETTINGS },
      trk: async argv => {
        if (argv[2] === 'X-1') return status('First done')
        await clock.sleep(1_000)
        return status('Second done')
      },
    })
    await start($)

    const ui = await openPane($)
    await clock.settle()
    expect(slowReads).toBeGreaterThan(0)
    for (const wait of [1_000, 5_000]) {
      await clock.advance(wait)
      expect((await ui.find({ key: keyOf('X-1') }))?.text).toContain('[First done]')
      expect((await ui.find({ key: keyOf('X-2') }))?.text).toContain('[Second done]')
    }
    await ui.unmount()
  })

  // The same for Claude, who is told what the state holds once its own read
  // ends: here another query's read, begun later, has ended before it.
  test('a query whose own read ends late still answers from the latest', async ($, on) => {
    const clock = mock.clock(on)
    let row = ticketRow('jira', 'X-1', { title: 'Old title' })
    let isSlow = false
    const calls = world(on, async sql => {
      if (!isItemsLoad(sql)) return unasked(sql)
      const answer = JSON.stringify([row])
      if (isSlow) await clock.sleep(1_000)
      return answer
    })
    await start($)
    await callQuery($, {})

    isSlow = true
    const before = calls.sql.filter(isItemsLoad).length
    const late = callQuery($, { id: 'X-1' })
    await clock.settle()
    expect(calls.sql.filter(isItemsLoad)).toHaveLength(before + 1)
    isSlow = false
    row = ticketRow('jira', 'X-1', { title: 'New title' })
    expect((await callQuery($, { id: 'X-1' })).result).toContain('New title')
    await clock.advance(1_000)
    expect((await late).result).toContain('New title')
  })

  // What bd said of a project the session has left is no warning about the
  // beads of the one it is in.
  test('a refresh that ends after the session moved warns of nothing', async ($, on) => {
    const clock = mock.clock(on)
    let root = ROOT
    const calls = world(
      on,
      holding([ticketRow('bd', 'ws-a')]),
      async () => {
        await clock.sleep(1_000)
        return 'Error: timed out'
      },
      () => root,
    )
    await start($)

    const asked = callQuery($, {})
    await clock.settle()
    expect(calls.bd).toHaveLength(1)
    root = '/work/other'
    await callQuery($, { kind: 'decision' })
    await clock.advance(1_000)
    // The call that asked is still told.
    expect((await asked).result).toContain('Warning: bead statuses may be stale: bd list exited 0 without a list')
    const ui = await $.ui.mount(PANE)
    expect(await ui.find({ type: 'Text', text: /did not answer/ })).toBeUndefined()
    await ui.unmount()
  })

  // Beads are bd's alone: a list of them must not wait on a tracker that has
  // no part in it, even one the open pane is already asking.
  test('a list of beads waits for bd only', async ($, on) => {
    const clock = mock.clock(on)
    const calls = world(on, holding([ticketRow('made', 'X-1'), ticketRow('bd', 'ws-a')]), () => '[{"id":"ws-a","title":"A bead","status":"blocked"}]', undefined, closedPane(), {
      files: { [SETTINGS_PATH]: SETTINGS },
      trk: async () => {
        await clock.sleep(15_000)
        return { deny: 'timed out' }
      },
    })
    await start($)

    expect((await callQuery($, { kind: 'bead' })).result).toContain('ws-a  bead  blocked  A bead')
    expect(calls.trk).toEqual([])
    const ui = await openPane($)
    await clock.settle()
    expect(calls.trk).toHaveLength(1)
    expect((await callQuery($, { kind: 'bead' })).result).toContain('ws-a  bead  blocked  A bead')
    expect((await callQuery($, { kind: 'decision' })).result).toContain('0 open')
    await clock.advance(15_000)
    await ui.unmount()
  })

  // Claude often queries as the pane opens; each command must run once.
  test('a refresh under way is waited for, not repeated', async ($, on) => {
    const clock = mock.clock(on)
    let answer = (_: { stdout: string }): void => undefined
    const calls = world(on, holding([ticketRow('made', 'X-1'), ticketRow('bd', 'ws-a')]), () => '[]', undefined, closedPane(), {
      files: { [SETTINGS_PATH]: SETTINGS },
      trk: () => new Promise<{ stdout: string }>(resolve => (answer = resolve)),
    })
    await start($)

    const asked = [callQuery($, {}), callQuery($, {})]
    await clock.settle()
    answer(status('Doing'))
    for (const one of await Promise.all(asked)) expect(one.result).toContain('Fix login (Doing)')
    expect(calls.trk).toHaveLength(1)
    expect(calls.bd).toHaveLength(1)
  })

  // Anyone may write a ticket: what they wrote is shown, and what a terminal
  // would act on is not. The status stays as it was.
  test('a ticket expands to what its content command prints', async ($, on) => {
    const row = ticketRow('made', 'X-1', { status: 'Done', settled_at: '2026-12-21T12:00:00.000Z' })
    const calls = world(on, holding([row]), undefined, undefined, closedPane(), {
      files: { [SETTINGS_PATH]: SETTINGS },
      trk: async () => ({ stdout: '\u001b[31mBroken\u001b[0m login\u0007\n\u001b]0;owned\u0007Steps\n' }),
    })
    await start($)

    const ui = await openPane($)
    await ui.press({ key: 'show done' })
    await ui.press({ key: keyOf('X-1') })
    await ui.press({ key: keyOf('X-1') })
    expect(await ui.find({ type: 'Text', text: '      Broken login' })).toBeDefined()
    expect(await ui.find({ type: 'Text', text: '      Steps' })).toBeDefined()
    expect(calls.trk).toEqual([{ argv: ['trk', 'show', 'X-1'], cwd: '/home/pat' }])
    expect(calls.sql.some(sql => sql.includes('"states":'))).toBe(false)
    await ui.press({ key: keyOf('X-1') })
    expect(await ui.find({ type: 'Text', text: '      Steps' })).toBeUndefined()
    await ui.unmount()
  })

  // An answer comes seconds later, when the person may have moved on: it must
  // not open again what they closed, nor stand under another ticket.
  test('an answer that comes after another ticket was expanded is dropped', async ($, on) => {
    const clock = mock.clock(on)
    const files = { [SETTINGS_PATH]: JSON.stringify({ made: { content: ['trk', 'show', '{id}'] } }) }
    const trk = async (argv: readonly string[]) => {
      if (argv[2] === 'X-1') await clock.sleep(1_000)
      return { stdout: `Text of ${argv[2]}` }
    }
    world(on, holding([ticketRow('made', 'X-1'), ticketRow('made', 'X-2')]), undefined, undefined, closedPane(), { files, trk })
    await start($)

    const ui = await openPane($)
    await ui.press({ key: keyOf('X-1') })
    const slow = ui.press({ key: keyOf('X-1') })
    await clock.settle()
    expect(await ui.find({ type: 'Text', text: '      Asking made…' })).toBeDefined()
    await ui.press({ key: keyOf('X-2') })
    await ui.press({ key: keyOf('X-2') })
    await clock.advance(1_000)
    await slow
    expect(await ui.find({ type: 'Text', text: '      Text of X-2' })).toBeDefined()
    expect(await ui.find({ type: 'Text', text: /Text of X-1/ })).toBeUndefined()
    await ui.unmount()
  })

  // The host draws nothing at all of a tree too large, not even the row that
  // would collapse it: a long ticket must leave the pane usable. Wide lines
  // reach that limit as short ones do.
  test('content too long to draw is cut, and the row still collapses it', async ($, on) => {
    let text = 'x\n'.repeat(20_000)
    let isStdoutTruncated = false
    const rows = [ticketRow('made', 'X-1'), ticketRow('bd', 'ws-a')]
    world(on, holding(rows), argv => (argv[1] === 'show' ? text : '[{"id":"ws-a","title":"A bead","status":"open"}]'), undefined, closedPane(), {
      files: { [SETTINGS_PATH]: SETTINGS },
      trk: async argv => (argv[1] === 'show' ? { stdout: text, isStdoutTruncated } : { exitCode: 1 }),
    })
    await start($)

    const ui = await openPane($, 300)
    const expand = async (key: string) => {
      // The first press selects a row that is not selected yet.
      await ui.press({ key })
      if ((await ui.find({ key: `${key}+detail` })) === undefined) await ui.press({ key })
      const cut = await ui.find({ type: 'Text', text: /cut here/ })
      expect(await ui.find({ key: `${key}+detail` })).toBeDefined()
      await ui.press({ key })
      expect(await ui.find({ key: `${key}+detail` })).toBeUndefined()
      return cut?.text.trim()
    }
    for (const key of [keyOf('X-1'), keyOf('ws-a', 'bd')]) {
      text = 'x\n'.repeat(20_000)
      expect(await expand(key)).toBe('… cut here: 19000 more lines')
      text = `${'y'.repeat(280)}\n`.repeat(20_000)
      expect(await expand(key)).toBe('… cut here: there is more')
      text = 'short\n'
      expect(await expand(key)).toBeUndefined()
    }
    isStdoutTruncated = true
    expect(await expand(keyOf('X-1'))).toBe('… cut here: there is more')
    await ui.unmount()
  })

  // Why it failed, then what there is to show anyway.
  test('a content command that fails gives the reason, then what the ledger holds', async ($, on) => {
    let fail = async (): Promise<{ exitCode: number; stderr: string } | { deny: string }> => ({ exitCode: 1, stderr: '\u001b[31mno such issue\nmore' })
    world(on, holding([ticketRow('made', 'X-1')]), undefined, undefined, closedPane(), {
      files: { [SETTINGS_PATH]: SETTINGS },
      trk: async argv => (argv[1] === 'show' ? fail() : { exitCode: 1 }),
    })
    await start($)

    const ui = await openPane($)
    await ui.press({ key: keyOf('X-1') })
    await ui.press({ key: keyOf('X-1') })
    expect((await ui.find({ type: 'Text', text: '      no such issue' }))?.props.color).toBe('red')
    expect(await ui.find({ type: 'Text', text: '      In Progress, as of Dec 21' })).toBeDefined()
    await ui.press({ key: keyOf('X-1') })
    fail = async () => ({ deny: 'timed out' })
    await ui.press({ key: keyOf('X-1') })
    expect((await ui.find({ type: 'Text', text: /could not run trk/ }))?.text).toMatch(/timed out/)
    await ui.unmount()
  })

  // Most people have no such file, and must not be told so; one that does
  // not work must say why, without costing them their beads.
  test('no settings say nothing; bad ones say why, and beads go on', async ($, on) => {
    const files: Record<string, string | null> = {}
    const calls = world(on, holding([ticketRow('bd', 'ws-a')]), () => '[{"id":"ws-a","title":"A bead","status":"blocked"}]', undefined, closedPane(), { files })
    await start($)

    const ui = await openPane($)
    expect(calls.read).toContain(SETTINGS_PATH)
    expect(await ui.find({ type: 'Text', text: /Tracker settings/ })).toBeUndefined()
    expect(await ui.find({ type: 'Text', text: /Ledger error/ })).toBeUndefined()

    files[SETTINGS_PATH] = '{"made": {"content": []}}'
    await callQuery($, {})
    expect((await ui.find({ type: 'Text', text: /Tracker settings/ }))?.text).toBe('Tracker settings: made: content must be a list of text')
    files[SETTINGS_PATH] = null
    expect((await callQuery($, {})).result).toContain('ws-a  bead  blocked  A bead')
    expect((await ui.find({ type: 'Text', text: /Tracker settings/ }))?.text).toMatch(/^Tracker settings: the file could not be read/)
    files[SETTINGS_PATH] = '{}'
    await callQuery($, {})
    expect(await ui.find({ type: 'Text', text: /Tracker settings/ })).toBeUndefined()
    await ui.unmount()
  })

  test('trackers_file names another file, from the home folder', { options: { trackers_file: '~/mine/trackers.json' } }, async ($, on) => {
    const calls = world(on, holding([ticketRow('made', 'X-1')]), undefined, undefined, closedPane(), {
      files: { '/home/pat/mine/trackers.json': SETTINGS },
      trk: async () => status('Doing'),
    })
    await start($)

    expect((await callQuery($, {})).result).toContain('(Doing)')
    expect(new Set(calls.read)).toEqual(new Set(['/home/pat/mine/trackers.json']))
  })

  test('on Windows trackers_file may name a drive', { options: { trackers_file: 'D:\\t.json' } }, async ($, on) => {
    const env = { USERPROFILE: 'C:\\Users\\pat' }
    const calls = world(on, holding([]), undefined, undefined, closedPane(), { files: {}, env, machine: { sysname: 'Windows_NT', machine: 'arm64' } })
    await start($)
    // The host these tests run on is no Windows, and takes the path for one within its folder.
    expect(calls.read.length).toBeGreaterThan(0)
    expect(calls.read.every(path => path.endsWith('/ledger-pane/D:\\t.json'))).toBe(true)
  })

  test('on Windows trackers_file may begin at the home folder', { options: { trackers_file: '~\\t.json' } }, async ($, on) => {
    const env = { USERPROFILE: 'C:\\Users\\pat' }
    const calls = world(on, holding([]), undefined, undefined, closedPane(), { files: {}, env, machine: { sysname: 'Windows_NT', machine: 'arm64' } })
    await start($)
    expect(calls.read.length).toBeGreaterThan(0)
    expect(calls.read.every(path => path.endsWith('/ledger-pane/C:/Users/pat/t.json'))).toBe(true)
  })

  // The person named this file, so its absence is a mistake to be told of.
  test('a trackers_file that is not there is a problem', { options: { trackers_file: '~/mine/trackers.json' } }, async ($, on) => {
    world(on, holding([]))
    await start($)
    const ui = await openPane($)
    expect((await ui.find({ type: 'Text', text: /Tracker settings/ }))?.text).toBe(
      'Tracker settings: trackers_file names a file that is not there: /home/pat/mine/trackers.json',
    )
    await ui.unmount()
  })

  // Read from the working folder, a relative path would let a cloned
  // repository supply the commands.
  test('a relative trackers_file never names a project’s file', { options: { trackers_file: 'trackers.json' } }, async ($, on) => {
    const calls = world(on, holding([]), undefined, undefined, closedPane())
    await start($)
    await callQuery($, {})
    expect(new Set(calls.read)).toEqual(new Set(['/home/pat/trackers.json']))
  })

  test('an empty trackers_file is the default file', { options: { trackers_file: ' ' } }, async ($, on) => {
    const calls = world(on, holding([]), undefined, undefined, closedPane())
    await start($)
    await callQuery($, {})
    expect(new Set(calls.read)).toEqual(new Set([SETTINGS_PATH]))
  })

  // An open ticket's tracker says when it is done. A settled one is asked
  // about no more, so one reopened upstream would stay done but for the
  // person; and one whose command cannot be built is never asked about.
  test('a live tracker’s ticket offers reopen when settled, and done only when it cannot be asked', async ($, on) => {
    const linked = { links: ['https://x.test/'], status: { run: ['trk', 'status', '{url}'], state: 'state', closed: [] } }
    const settled = { settled_at: '2026-12-21T12:00:00.000Z' }
    const rows = [
      ticketRow('made', 'X-1'),
      ticketRow('made', 'X-2', settled),
      ticketRow('jira', 'X-3'),
      ticketRow('linked', 'L-1', { url: 'https://x.test/1' }),
      ticketRow('linked', 'L-2'),
      ticketRow('linked', 'L-3', { url: 'https://y.test/1' }),
      ticketRow('linked', 'L-4', settled),
    ]
    const calls = world(on, holding(rows), undefined, undefined, closedPane(), {
      files: { [SETTINGS_PATH]: JSON.stringify({ ...JSON.parse(SETTINGS), linked }) },
      trk: async () => ({ exitCode: 1 }),
    })
    await start($)

    const ui = await openPane($)
    await ui.press({ key: 'show done' })
    const offers = async (tracker: string, id: string) => {
      await ui.press({ key: keyOf(id, tracker) })
      return [(await ui.find({ key: 'done' })) !== undefined, (await ui.find({ key: 'reopen' })) !== undefined]
    }
    expect(await offers('made', 'X-1')).toEqual([false, false])
    expect(await offers('made', 'X-2')).toEqual([false, true])
    expect(await offers('jira', 'X-3')).toEqual([true, false])
    expect(await offers('linked', 'L-1')).toEqual([false, false])
    expect(await offers('linked', 'L-2')).toEqual([true, false])
    expect(await offers('linked', 'L-3')).toEqual([true, false])
    expect(await offers('linked', 'L-4')).toEqual([false, true])
    await ui.press({ key: 'reopen' })
    expect(calls.sql.find(sql => sql.includes('"actor":"person"'))).toMatch(/"id":"L-4".*"isOpen":true/)
    await ui.unmount()
  })

  // The person corrects their file and looks again at once: a ticket that
  // could not be asked about must not count as asked.
  test('corrected settings take effect at the next refresh', async ($, on) => {
    const entry = (link: string) => JSON.stringify({ made: { links: [link], status: { run: ['trk', 'status', '{url}'], state: 'state', closed: [] } } })
    const files: Record<string, string> = { [SETTINGS_PATH]: entry('https://y.test/') }
    const calls = world(on, holding([ticketRow('made', 'X-1', { url: 'https://x.test/1' })]), undefined, undefined, closedPane(), {
      files,
      trk: async () => status('Doing'),
    })
    await start($)

    await callQuery($, {})
    expect(calls.trk).toEqual([])
    files[SETTINGS_PATH] = entry('https://x.test/')
    expect((await callQuery($, {})).result).toContain('(Doing)')
  })

  // The person's own long text blanks the pane as a tracker's would.
  test('a long opening prompt is cut', async ($, on) => {
    const session = JSON.parse(UNASKED)[0]
    const long = JSON.stringify([{ ...session, first_prompt: 'x\n'.repeat(20_000) }])
    world(on, sql => (sql.includes('FROM sessions\nORDER BY') ? long : ''))
    await start($)

    const ui = await openPane($)
    const row = JSON.stringify({ row: 'session', project: ROOT, session: 'S-0001' })
    await ui.press({ key: row })
    await ui.press({ key: row })
    await ui.press({ key: 'opened-with' })
    expect((await ui.find({ type: 'Text', text: /cut here/ }))?.text).toBe('  … cut here: 19000 more lines')
    await ui.press({ key: 'opened-with' })
    expect(await ui.find({ type: 'Text', text: /cut here/ })).toBeUndefined()
    await ui.unmount()
  })

  // What a terminal would act on may already be in the database, written by
  // a version that kept it, or come from bd.
  test('titles, statuses and bd’s words are drawn and told as plain text', async ($, on) => {
    const hostile = { title: 'Fix\u001b[2J\n● ws-fake', status: '\u001b]0;owned\u0007Doing' }
    let show = 'Error: \u001b[31mno'
    const calls = world(on, holding([ticketRow('jira', 'X-1', hostile), ticketRow('bd', 'ws-a')]), argv => (argv[1] === 'show' ? show : 'x'))
    await start($)

    expect((await callQuery($, {})).result).toContain('jira X-1  ticket  open  Fix ● ws-fake (Doing, as of Dec 21)')
    const ui = await openPane($)
    expect((await ui.find({ key: keyOf('X-1', 'jira') }))?.text).toMatch(/● jira X-1 Fix ● ws-fake \[Doing, as of Dec 21\]$/)
    show = '\u001b[1mws-a\u001b[0m\u0007 text\n'
    await ui.press({ key: keyOf('ws-a', 'bd') })
    await ui.press({ key: keyOf('ws-a', 'bd') })
    expect(calls.bd.at(-1)?.argv[1]).toBe('show')
    expect(await ui.find({ type: 'Text', text: '      ws-a text' })).toBeDefined()
    await ui.unmount()
  })
})

describe('the copy made before an upgrade', () => {
  const FOLDER = '/home/pat/.claude/ledger-pane'
  /** A copy's name as one made `days` days ago, where the test runs, has it. */
  const madeAgo = (days: number): string => {
    const today = new Date()
    const at = new Date(today.getFullYear(), today.getMonth(), today.getDate() - days)
    return `ledger-v3-${at.getFullYear()}-${String(at.getMonth() + 1).padStart(2, '0')}-${String(at.getDate()).padStart(2, '0')}.db`
  }
  const holdingFiles = (...names: string[]): Machine => ({ files: Object.fromEntries(names.map(name => [`${FOLDER}/${name}`, ''])) })
  /** A sound database holding nothing, of schema `version` until it is migrated. */
  const sound = (version: number = SCHEMA_VERSION) => {
    let held = version
    return (sql: string): string => {
      held = Number(/PRAGMA user_version = (\d+);/.exec(sql)?.[1] ?? held)
      if (sql.includes('PRAGMA integrity_check;')) return '[{"integrity_check":"ok"}]'
      if (sql.includes('AS oldest')) return '[{"oldest":"2020-01-01T00:00:00.000Z"}]'
      return sql.includes('PRAGMA user_version;') ? `[{"user_version":${held}}]` : ''
    }
  }

  // The order is the point: a copy made after is a copy of the wrong thing.
  test('an older ledger is copied, then upgraded', async ($, on) => {
    const calls = world(on, sound(3))
    await start($)
    const migrated = calls.sql.findIndex(sql => sql.includes('PRAGMA user_version = 4;'))
    expect(calls.copied).toEqual([{ after: expect.any(Number), database: `${FOLDER}/ledger.db`, version: 3, day: madeAgo(0).slice(10, 20) }])
    expect(migrated).toBeGreaterThanOrEqual(calls.copied[0]?.after as number)
    const ui = await openPane($, 200)
    expect((await ui.find({ type: 'Text', text: /upgraded today/ }))?.text).toContain(madeAgo(0))
    await ui.unmount()
  })

  test('a ledger that cannot be copied is left as it is, and the pane says why', async ($, on) => {
    const calls = world(on, sound(3), undefined, undefined, undefined, { files: {}, isCopied: false })
    await start($)
    expect(calls.sql.some(sql => sql.includes('PRAGMA user_version = 4;'))).toBe(false)
    const ui = await openPane($)
    expect((await ui.find({ type: 'Text', text: /not upgraded/ }))?.text).toMatch(/could not be copied first: disk I\/O error/)
    await ui.unmount()
  })

  // The person must learn of the copy while it is there to be used.
  test('the pane says where the copy is and how long it is kept, on the day it is made', async ($, on) => {
    world(on, sound(), undefined, undefined, { isUp: false, painted: [] }, holdingFiles(madeAgo(0), madeAgo(3)))
    await start($)
    const ui = await openPane($, 200)
    const said = (await ui.find({ type: 'Text', text: /upgraded today/ }))?.text ?? ''
    expect(said).toContain(`~/.claude/ledger-pane/${madeAgo(0)}`)
    const until = new Date()
    until.setDate(until.getDate() + 30)
    expect(said).toMatch(new RegExp(`kept until [A-Z][a-z]+ ${until.getDate()}, ${until.getFullYear()}`))
    await ui.unmount()
  })

  test('nothing is said of a copy on later days', async ($, on) => {
    world(on, sound(), undefined, undefined, { isUp: false, painted: [] }, holdingFiles(madeAgo(1)))
    await start($)
    const ui = await openPane($)
    expect(await ui.find({ type: 'Text', text: /upgraded today/ })).toBeUndefined()
    await ui.unmount()
  })

  // Kept as long as done items are, 30 days unless the person says otherwise.
  test('a session’s start deletes the copies whose time is up, and nothing else', async ($, on) => {
    const calls = world(on, sound(), undefined, undefined, { isUp: false, painted: [] }, holdingFiles(madeAgo(31), madeAgo(30), 'trackers.json.bak', 'ledger-1.0.0.db'))
    await start($)
    expect(calls.deleted).toEqual([`${FOLDER}/${madeAgo(31)}`])
  })

  // Tidying is no reason to be without a ledger.
  test('a copy that cannot be judged or deleted does not stop the ledger', async ($, on) => {
    const database = sound()
    const calls = world(on, sql => (sql.includes('integrity_check') ? null : database(sql)), undefined, undefined, { isUp: false, painted: [] }, holdingFiles(madeAgo(31)))
    await start($)
    expect(calls.deleted).toEqual([])
    const ui = await openPane($)
    expect(await ui.find({ type: 'Text', text: /Ledger error/ })).toBeUndefined()
    await ui.unmount()
  })
})

describe('the ledger’s program on each kind of machine', () => {
  const WINDOWS = { sysname: 'Windows_NT', machine: 'x86_64' }

  test('the pane says when there is no build for the machine, and work goes on', async ($, on) => {
    const calls = world(on, empty, undefined, undefined, undefined, { files: {}, machine: { sysname: 'FreeBSD', machine: 'x86_64' } })
    on('tool.call', { tool: 'Bash' }, () => ({ result: { stdout: 'done', stderr: '', interrupted: false } }))
    await start($)
    const ui = await openPane($, 300)
    expect((await ui.find({ type: 'Text', text: /no build/ }))?.text).toContain(
      'there is no build of the ledger’s program for FreeBSD x86_64. There are builds for macOS, Linux and Windows, each for ARM and for Intel or AMD.',
    )
    await ui.unmount()
    const ran = await $.tool.call({ tool: 'Bash', command: 'bd create --title=x' })
    expect('result' in ran && (ran.result as { stdout: string }).stdout).toBe('done')
    expect(calls.sql).toEqual([])
  })

  test('the pane says when the program will not start', async ($, on) => {
    world(on, empty, undefined, undefined, undefined, { files: {}, isStarting: false })
    await start($)
    const ui = await openPane($, 300)
    expect((await ui.find({ type: 'Text', text: /could not run the ledger’s program/ }))?.text).toContain('it is blocked')
    await ui.unmount()
  })

  // Claude Code and git name one folder in two ways there.
  test('on Windows the ledger and a project are named as git names them', async ($, on) => {
    const env = { USERPROFILE: 'C:\\Users\\pat' }
    const calls = world(on, empty, undefined, () => 'c:\\work\\app', undefined, { files: {}, env, machine: WINDOWS })
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)
    await $.prompt.submit({ text: 'hello', wait: false, origin: { kind: 'composer' } })
    expect([...calls.programs].every(path => path.endsWith('programs/windows-x86_64/ledger-pane.exe'))).toBe(true)
    expect([...calls.databases]).toEqual(['C:/Users/pat/.claude/ledger-pane/ledger.db'])
    expect(registered(calls, 'C:/work/app')).toBe(true)
  })

  // A terminal there keeps a folder as it was typed, in any letter case.
  test('on Windows a folder’s project is the one the program tells', async ($, on) => {
    const projectOf = (folder: string) => (folder === 'C:/work/app/src' ? { root: 'C:/Work/App', remote: null } : null)
    const calls = world(on, empty, undefined, () => 'c:\\work\\app\\src', undefined, { files: {}, env: { USERPROFILE: 'C:\\Users\\pat' }, machine: WINDOWS, projectOf })
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)
    await $.prompt.submit({ text: 'hello', wait: false, origin: { kind: 'composer' } })
    expect(registered(calls, 'C:/Work/App')).toBe(true)
    expect(registered(calls, 'C:/work/app/src')).toBe(false)
  })

  // Filed by a guess, the same work may be two projects, so the person is told.
  test('on Windows a project the program cannot tell is said in the pane', async ($, on) => {
    const calls = world(on, empty, undefined, () => 'C:\\work\\app', undefined, { files: {}, env: { USERPROFILE: 'C:\\Users\\pat' }, machine: WINDOWS })
    on('prompt.submit', (_$, e) => ({ text: e.text, context: e.context }))
    await start($)
    await $.prompt.submit({ text: 'hello', wait: false, origin: { kind: 'composer' } })
    expect(registered(calls, 'C:/work/app')).toBe(true)
    const ui = await openPane($, 300)
    expect((await ui.find({ type: 'Text', text: /finding the project/ }))?.text).toContain('git cannot be run')
    await ui.unmount()
  })

  test('on Windows a bead made through PowerShell is recorded', async ($, on) => {
    const calls = world(on, empty, argv => (argv[1] === 'config' ? 'probe\n' : '[{"id":"probe-1z1","title":"x","status":"open"}]'), undefined, undefined, { files: {}, env: { USERPROFILE: 'C:\\Users\\pat' }, machine: WINDOWS })
    on('tool.call', { tool: /^PowerShell$/ }, () => ({ result: { stdout: '✓ Created issue: probe-1z1 — x', stderr: '', interrupted: false } }))
    await start($)
    await $.tool.call({ tool: 'PowerShell', command: 'bd.exe create --title=x' } as never)
    expect(calls.sql.some(sql => sql.includes('INSERT INTO items') && sql.includes('probe-1z1'))).toBe(true)
  })
})

describe('the terminal view', () => {
  const BIN = '/home/pat/.claude/ledger-pane/bin'
  const type = async ($: Engine) =>
    $.command.run({ command: 'ledger-terminal', args: '', origin: { kind: 'composer' }, presentation: { isFullscreen: false, columns: 80 } } as Parameters<Engine['command']['run']>[0])

  test('/ledger-terminal has the program copy itself and says how to start it', async ($, on) => {
    const asked: unknown[] = []
    world(on, empty, undefined, undefined, undefined, {
      files: {},
      install: async input => {
        asked.push(input)
        return input.is_update === true ? null : { path: `${BIN}/ledger-pane`, version: '3.2.0' }
      },
    })
    await start($)
    expect((await type($)).text).toBe(terminalWords(false, '3.2.0'))
    expect(asked).toEqual([
      { folder: BIN, is_update: true },
      { folder: BIN, is_update: false },
    ])
  })

  test('on Windows it is for PowerShell', async ($, on) => {
    world(on, empty, undefined, undefined, undefined, {
      files: {},
      machine: { sysname: 'Windows_NT', machine: 'x86_64' },
      env: { USERPROFILE: 'C:\\Users\\Pat Doe' },
      install: async input => ({ path: String(input.folder), version: '3.1.0' }),
    })
    await start($)
    expect((await type($)).text).toBe(terminalWords(true, '3.1.0'))
  })

  test('/ledger-terminal says why there is no copy', async ($, on) => {
    world(on, empty, undefined, undefined, undefined, {
      files: {},
      install: async () => 'the program could not be copied: no space left',
    })
    await start($)
    expect((await type($)).text).toBe('The terminal view could not be put in place: the program could not be copied: no space left')
  })

  // The view may say more of what is wrong with a ledger than the pane does.
  test('/ledger-terminal works when the ledger does not open', async ($, on) => {
    world(on, () => null, undefined, undefined, undefined, {
      files: {},
      install: async () => ({ path: `${BIN}/ledger-pane`, version: '3.1.0' }),
    })
    await start($)
    expect((await type($)).text).toBe(terminalWords(false, '3.1.0'))
  })

  // Running the old copy for its version may take seconds.
  test('a start does not wait for the copy, and says nothing when it fails', async ($, on) => {
    let fail = (): void => {}
    const failing = new Promise<string>(resolve => {
      fail = () => resolve('the program could not be copied: no')
    })
    let isAsked = false
    world(on, empty, undefined, undefined, undefined, {
      files: {},
      install: () => {
        isAsked = true
        return failing
      },
    })
    await start($)
    expect(isAsked).toBe(true)
    fail()
    const ui = await openPane($)
    expect(await ui.find({ type: 'Text', text: /could not be copied/ })).toBeUndefined()
    await ui.unmount()
  })
})

describe('a notification on the phone', () => {
  const AWAY = { result: { pushSent: true, localSent: false } }
  const PRESENT = { result: { pushSent: false, localSent: false, disabledReason: 'user_present' } }

  /** A chat whose decisions are kept, by their titles; `answer` is what Claude Code says to a push, the plugin's or Claude's, and `settled` holds the titles of those that wait no more. */
  const asking = async ($: Engine, on: On, answer: () => unknown, settled: ReadonlySet<string> = new Set(), isUnread: () => boolean | Promise<never> = () => false, machine: Partial<Machine> = {}, isInteractive = true, now = 0, drop?: string, submits: () => unknown = () => undefined) => {
    const clock = mock.clock(on, { now })
    const pushed: string[] = []
    on('tool.call', { tool: 'PushNotification' }, (_$, e) => {
      pushed.push((e as unknown as { message: string }).message)
      return answer() as never
    })
    on('turn.start', (_$, e) => ({ turnId: e.turnId }))
    on('turn.complete', (_$, e) => ({ text: e.answer }))
    // What the plugin wakes Claude with; `drop` is why Claude Code takes none, and `submits` what happens before it says so.
    const woken: string[] = []
    on('prompt.submit', async (_$, e) => {
      if (e.origin?.kind !== 'plugin') return { text: e.text }
      woken.push(e.text)
      await submits()
      return drop === undefined ? { text: e.text } : { drop }
    })
    const kept: { id: string; title: string }[] = []
    const signs: [string, string][] = []
    world(on, sql => {
      const opened = /"title":"([^"]*)".*?"id":"(D-[0-9A-Z]{4})"/.exec(sql)
      if (sql.includes('INSERT INTO items') && opened !== null) kept.push({ title: opened[1] ?? '', id: opened[2] ?? '' })
      if (!isItemsLoad(sql)) return unasked(sql)
      const unread = isUnread()
      if (unread !== false) return unread === true ? null : unread
      const open = kept.filter(({ title }) => !settled.has(title))
      return JSON.stringify(open.map(({ id, title }) => ({ ...ticketRow('', id, { reported_at: null }), kind: 'decision', title, status: 'open' })))
    }, undefined, undefined, undefined, { files: {}, signs, ...machine })
    await $.session.start({ cwd: ROOT, surface: 'terminal', isInteractive })
    /** What was kept of each, step by step. */
    const came = () => {
      const [, text] = signs.filter(([path]) => /[\\/]notifications[\\/][\w-]+\.json$/.test(path)).at(-1) ?? ['', '[]']
      return (JSON.parse(text) as { what: string }[]).map(({ what }) => what)
    }
    return { clock, pushed, woken, came }
  }

  test('several decisions are one notification, a while after the first, and not again', async ($, on) => {
    const { clock, pushed } = await asking($, on, () => AWAY)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(10_000)
    await callLedger($, { action: 'open', title: 'b' })
    await clock.advance(40_000)
    expect(pushed).toEqual([])
    await clock.advance(20_000)
    expect(pushed).toEqual(['2 decisions wait for you. Type /ledger decisions'])
    await clock.advance(30 * 60_000)
    expect(pushed.length).toBe(1)
  })

  test('of what a chat in the background asks the person is told as well', async ($, on) => {
    const { clock, pushed } = await asking($, on, () => AWAY, undefined, undefined, { env: { CLAUDE_JOB_DIR: '/home/pat/.claude/jobs/3f0c12ab' } })
    expect((await callLedger($, { action: 'open', title: 'a' })).result).toContain('PushNotification')
    await clock.advance(62_000)
    expect(pushed).toHaveLength(1)
  })

  test('a prompt that nobody typed in the background calls none off, and one that the person typed does', async ($, on) => {
    on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
    const { clock, pushed, came } = await asking($, on, () => AWAY, undefined, undefined, { env: { CLAUDE_JOB_DIR: '/home/pat/.claude/jobs/3f0c12ab' } })
    const goesOn = () => $.prompt.submit({ text: 'go on', origin: { kind: 'composer' }, wait: true })
    await callLedger($, { action: 'open', title: 'a' })
    await goesOn()
    await clock.advance(62_000)
    expect(pushed).toHaveLength(1)
    expect(came()).not.toContain('Called off: you wrote in the chat.')
    await $.prompt.edit({ origin: { kind: 'composer' }, text: '', cursor: 0, start: 0, end: 0, inputText: 'g' } as never)
    await goesOn()
    await clock.advance(2_000)
    expect(came()).toContain('Called off: you wrote in the chat.')
  })

  // The person's own condition: sending one must never hold Claude up.
  test('Claude goes on while one is never answered', async ($, on) => {
    const { clock, pushed } = await asking($, on, () => new Promise(() => undefined))
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(62_000)
    expect(pushed.length).toBe(1)
    expect((await callLedger($, { action: 'open', title: 'b' })).result).toMatch(/^Opened/)
    await clock.advance(5 * 60_000)
    expect(pushed.length).toBe(1)
    expect((await callQuery($, { kind: 'decision' })).result).toMatch(/2 open/)
  })

  test('one who is at the terminal is told once they leave', async ($, on) => {
    let answer: unknown = PRESENT
    const { clock, pushed } = await asking($, on, () => answer)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(62_000)
    expect(pushed.length).toBe(1)
    answer = AWAY
    await clock.advance(62_000)
    expect(pushed.length).toBe(2)
    await clock.advance(30 * 60_000)
    expect(pushed.length).toBe(2)
  })

  // Most of what comes into a chat that coordinates agents is not the person's.
  test('what a task, a schedule or another session sends keeps nobody from being told', async ($, on) => {
    const { clock, pushed } = await asking($, on, () => AWAY)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(10_000)
    for (const kind of ['task-notification', 'scheduled-trigger', 'peer'] as const) await $.prompt.submit({ text: 'done', origin: { kind }, wait: true })
    await clock.advance(60_000)
    expect(pushed.length).toBe(1)
  })

  test('one is sent though the ledger cannot be read, and again later where sending failed', async ($, on) => {
    let isUnread = false
    let isFailing = true
    const answer = () => {
      if (isFailing) throw new Error('no answer')
      return AWAY
    }
    const { clock, pushed, came } = await asking($, on, answer, new Set(), () => isUnread)
    isUnread = true
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(62_000)
    expect(pushed).toEqual(['A decision waits for you: a · Type /ledger decisions'])
    expect(came()).toContain('The ledger did not answer, so this goes by what is known of it.')
    expect(came().at(-2)).toMatch(/^Failed: /)
    isUnread = false
    isFailing = false
    await clock.advance(62_000)
    expect(pushed.length).toBe(2)
    await clock.advance(30 * 60_000)
    expect(pushed.length).toBe(2)
  })

  /** Types `/ledger notifications`, and gives what is said. */
  const said = async ($: Engine): Promise<string> => {
    const { text } = await $.command.run({
      command: 'ledger',
      args: 'notifications',
      origin: { kind: 'bridge' },
      presentation: { isFullscreen: false, columns: 80 },
    } as Parameters<Engine['command']['run']>[0])
    return String(text)
  }

  /** One that Claude sends, or an agent of its, as the plugin's hooks hear it. */
  const claudeSends = ($: Engine, message: string, agentId?: string) =>
    $.tool.call({ tool: 'PushNotification', message, status: 'proactive', ...(agentId === undefined ? {} : { agentId }) } as Parameters<Engine['tool']['call']>[0])
  const MESSAGE_A = 'A decision waits for you: a · Type /ledger decisions'
  const OFF_FILE = '/home/pat/.claude/ledger-pane/no-notifications'

  test('Claude is asked to send one as it records a decision, with the message of all that wait', async ($, on) => {
    const { clock, came } = await asking($, on, () => AWAY)
    const first = String((await callLedger($, { action: 'open', title: 'a' })).result)
    expect(first).toMatch(/^Opened D-\w+\. Resolve it with this id once the person answers\.\n/)
    for (const part of ['PushNotification once', '"proactive"', 'load it first', `\n${MESSAGE_A}\n`, 'after the last', 'go on with your work']) expect(first).toContain(part)
    expect((await callLedger($, { action: 'open', title: 'b' })).result).toContain('\n2 decisions wait for you. Type /ledger decisions\n')
    await clock.advance(2_000)
    expect(came()).toContain('Claude was asked to send it.')
  })

  test('Claude is not asked where nobody is at the session, for an agent, or where they are off', async ($, on) => {
    const files: Record<string, string> = {}
    const { woken, clock } = await asking($, on, () => AWAY, new Set(), () => false, { files }, false)
    const open = async (more: object = {}) => String((await callLedger($, { action: 'open', title: 'a', ...more })).result)
    expect(await open()).toMatch(/answers\.$/)
    await $.session.attach({ surface: 'desktop', clientId: 'desktop-2' })
    expect(await open()).toContain('PushNotification')
    expect(await open({ agentId: 'a1' })).toMatch(/answers\.$/)
    files[OFF_FILE] = ''
    expect(await open()).toMatch(/answers\.$/)
    await clock.advance(5 * 60_000)
    expect(woken).toEqual([])
  })

  test('one that an agent recorded is sent by Claude all the same, a minute later', async ($, on) => {
    const { clock, woken } = await asking($, on, () => AWAY)
    await callLedger($, { action: 'open', title: 'a', agentId: 'a1' })
    await clock.advance(64_000)
    expect(woken.length).toBe(1)
  })

  test('recording answers in time where nobody says whether they are off, and Claude is woken once that is known', async ($, on) => {
    let isHanging = true
    const touching = (path: string, doing: 'write' | 'exists'): Promise<void> => (isHanging && doing === 'exists' && path === OFF_FILE ? new Promise(() => undefined) : Promise.resolve())
    const { clock, woken } = await asking($, on, () => AWAY, new Set(), () => false, { touching })
    let result = ''
    void callLedger($, { action: 'open', title: 'a' }).then(answer => (result = String(answer.result)))
    await clock.advance(5_000)
    expect(result).toMatch(/^Opened .*answers\.$/)
    isHanging = false
    await clock.advance(64_000)
    expect(woken.length).toBe(1)
  })

  test('one that Claude sent is not sent again, and the next comes ten minutes later', async ($, on) => {
    const { clock, pushed, woken, came } = await asking($, on, () => ({ ...AWAY, text: 'Mobile push requested.' }))
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(10_000)
    // In words of its own, but for the end; what Claude is answered is what Claude Code answered.
    expect(await claudeSends($, 'Is it a? · Type /ledger decisions')).toEqual({ ...AWAY, text: 'Mobile push requested.' } as never)
    await clock.advance(2_000)
    expect(came().at(-1)).toBe('Sent by Claude. Claude Code answered: Mobile push requested.')
    expect((await callLedger($, { action: 'open', title: 'b' })).result).toMatch(/answers\.$/)
    await clock.advance(9 * 60_000)
    expect(pushed.length).toBe(1)
    expect(woken).toEqual([])
    await clock.advance(70_000)
    expect(woken.length).toBe(1)
    expect(woken[0]).toContain('A decision waits for you: b · ')
  })

  test('a notification of Claude or an agent about something else, or one that did not go out, tells of nothing', async ($, on) => {
    let answer: unknown = AWAY
    const { clock, woken, came } = await asking($, on, () => answer)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(2_000)
    await claudeSends($, 'The build is done')
    await claudeSends($, 'Type /ledger decisions, said the agent', 'a1')
    answer = { deny: 'by a rule' }
    await claudeSends($, MESSAGE_A)
    await clock.settle()
    expect(came()).toContain('Claude tried to send it. Claude Code answered: Refused: by a rule')
    expect(came().some(what => what.startsWith('Sent by Claude'))).toBe(false)
    // It is still to be told, and said to be so after the plugin was loaded again.
    expect(came().at(-1)).toBe('Waits for its minute, or for ten after the one before it.')
    answer = AWAY
    expect((await callLedger($, { action: 'open', title: 'b' })).result).toContain('2 decisions wait')
    await clock.advance(64_000)
    expect(woken.length).toBe(1)
  })

  test('one recorded while Claude sends another is not taken for told', async ($, on) => {
    let say: (answer: unknown) => void = () => undefined
    let isSlow = true
    const { clock, woken } = await asking($, on, () => (isSlow ? new Promise(resolve => (say = resolve)) : AWAY))
    await callLedger($, { action: 'open', title: 'a' })
    const sending = claudeSends($, MESSAGE_A)
    await clock.advance(2_000)
    expect((await callLedger($, { action: 'open', title: 'b' })).result).toMatch(/answers\.$/)
    say(AWAY)
    await sending
    isSlow = false
    await clock.advance(11 * 60_000)
    expect(woken.length).toBe(1)
    expect(woken[0]).toContain('A decision waits for you: b · ')
  })

  test('Claude is not woken while it is sending one, but for one that never ends', async ($, on) => {
    let isSlow = true
    let say: (answer: unknown) => void = () => undefined
    const { clock, pushed, woken } = await asking($, on, () => (isSlow ? new Promise(resolve => (say = resolve)) : AWAY))
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(56_000)
    const sending = claudeSends($, MESSAGE_A)
    await clock.advance(16_000)
    expect(pushed.length).toBe(1)
    say(AWAY)
    await sending
    await clock.advance(11 * 60_000)
    expect([pushed.length, woken.length]).toEqual([1, 0])
    await callLedger($, { action: 'open', title: 'b' })
    // It ends with the test.
    claudeSends($, MESSAGE_A).catch(() => undefined)
    await clock.settle()
    isSlow = false
    await clock.advance(90_000)
    expect(woken.length).toBe(1)
  })

  test('Claude is not woken where it begins to send one while the plugin tries', async ($, on) => {
    const answers: ((answer: unknown) => void)[] = []
    const { clock, woken } = await asking($, on, () => new Promise(resolve => answers.push(resolve)))
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(62_000)
    const sending = claudeSends($, MESSAGE_A)
    await clock.settle()
    expect(answers.length).toBe(2)
    answers[0]?.(AWAY)
    await clock.advance(4_000)
    answers[1]?.(AWAY)
    await sending
    await clock.advance(30 * 60_000)
    expect(woken).toEqual([])
  })

  test('Claude is woken once where it sent none, and that it did not then either is said', async ($, on) => {
    const { clock, woken, came } = await asking($, on, () => AWAY)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(50_000)
    expect(woken).toEqual([])
    await clock.advance(14_000)
    expect(woken.length).toBe(1)
    for (const part of ['PushNotification once', '"proactive"', 'load it first', `\n${MESSAGE_A}\n`, 'Nothing else is to be done']) expect(woken[0]).toContain(part)
    expect(came().at(-1)).toBe('Claude is woken to send it.')
    expect(await said($)).not.toContain('No longer waiting')
    await $.turn.start({ turnId: 't', text: '' } as never)
    await $.turn.complete({ turnId: 'a', agentId: 'a1', reason: 'answer', answer: '' } as never)
    await clock.advance(2_000)
    expect(came().at(-1)).toBe('Claude is woken to send it.')
    await $.turn.complete({ turnId: 't', reason: 'answer', answer: '' } as never)
    await clock.advance(30 * 60_000)
    expect(came().at(-1)).toBe('Let go: it was not sent, though Claude was woken for it.')
    expect(woken.length).toBe(1)
  })

  test('one that Claude sends once it is woken is not let go, and the ten minutes begin with it', async ($, on) => {
    const { clock, woken, came } = await asking($, on, () => AWAY)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(64_000)
    await $.turn.start({ turnId: 't', text: '' } as never)
    await clock.advance(5 * 60_000)
    await claudeSends($, MESSAGE_A)
    await $.turn.complete({ turnId: 't', reason: 'answer', answer: '' } as never)
    await callLedger($, { action: 'open', title: 'b' })
    await clock.advance(9 * 60_000)
    expect(came().some(what => what.startsWith('Sent by Claude'))).toBe(true)
    expect(came().some(what => what.startsWith('Let go'))).toBe(false)
    expect(woken.length).toBe(1)
    await clock.advance(70_000)
    expect(woken.length).toBe(2)
  })

  test('one that Claude did not send in a turn that goes on is let go as it is woken for the next', async ($, on) => {
    const { clock, woken, came } = await asking($, on, () => AWAY)
    await $.turn.start({ turnId: 't', text: '' } as never)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(64_000)
    await callLedger($, { action: 'open', title: 'b' })
    await clock.advance(11 * 60_000)
    expect(woken.length).toBe(2)
    expect(came()).toContain('Let go: it was not sent, though Claude was woken for it.')
    expect(await said($)).not.toContain('No longer waiting')
  })

  // Whether a prompt is to enter the turn no hook is shown here, only that it does not wait for the end.
  test('Claude is woken in the middle of a long turn', async ($, on) => {
    const { clock, woken } = await asking($, on, () => AWAY)
    await $.turn.start({ turnId: 't', text: '' } as never)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(64_000)
    expect(woken.length).toBe(1)
  })

  test('nobody is woken while the person is at the terminal, and Claude once when they leave', async ($, on) => {
    let answer: unknown = PRESENT
    const { clock, pushed, woken } = await asking($, on, () => answer)
    await callLedger($, { action: 'open', title: 'a' })
    await claudeSends($, MESSAGE_A)
    await clock.advance(5 * 60_000)
    expect(pushed.length).toBeGreaterThan(4)
    expect(woken).toEqual([])
    answer = AWAY
    await clock.advance(30 * 60_000)
    expect(woken.length).toBe(1)
  })

  test('nobody is woken where nothing can send one', async ($, on) => {
    let disabledReason = 'config_off'
    const { clock, pushed, woken, came } = await asking($, on, () => ({ result: { pushSent: false, disabledReason } }))
    for (const title of ['a', 'b']) {
      await callLedger($, { action: 'open', title })
      await clock.advance(5 * 60_000)
      disabledReason = 'no_transport'
    }
    expect(pushed.length).toBe(2)
    expect(woken).toEqual([])
    expect(came().at(-1)).toBe('Let go: Claude Code can send none here.')
  })

  // Each request costs a call and a part of a turn that can reach nobody.
  test('Claude is not asked again where none can be sent, until the plugin’s own try gets through', async ($, on) => {
    let answer: unknown = { result: { pushSent: false, localSent: false, disabledReason: 'config_off' } }
    const { clock, pushed, woken } = await asking($, on, () => answer)
    const isAsked = async (title: string) => String((await callLedger($, { action: 'open', title })).result).includes('PushNotification')
    expect(await isAsked('a')).toBe(true)
    await clock.advance(62_000)
    expect(await isAsked('b')).toBe(false)
    await clock.advance(62_000)
    expect([pushed.length, woken.length]).toEqual([2, 0])
    // The person turned it on in /config: the next wakes Claude as ever, and it is asked again.
    answer = AWAY
    expect(await isAsked('c')).toBe(false)
    await clock.advance(62_000)
    expect([pushed.length, woken.length]).toEqual([3, 1])
    await clock.advance(11 * 60_000)
    expect(await isAsked('d')).toBe(true)
  })

  test('what Claude Code answers Claude says too whether it is asked for the next', async ($, on) => {
    let answer: unknown = { result: { pushSent: false, localSent: false, disabledReason: 'no_transport' } }
    const { clock, pushed } = await asking($, on, () => answer)
    const isAsked = async (title: string) => String((await callLedger($, { action: 'open', title })).result).includes('PushNotification')
    expect(await isAsked('a')).toBe(true)
    await claudeSends($, MESSAGE_A)
    expect(await isAsked('b')).toBe(false)
    // Calls them off, so that the plugin tries none itself meanwhile.
    await $.prompt.submit({ text: 'go on', origin: { kind: 'bridge' }, wait: true })
    answer = AWAY
    await claudeSends($, MESSAGE_A)
    await clock.advance(11 * 60_000)
    expect(pushed).toHaveLength(2)
    expect(await isAsked('c')).toBe(true)
  })

  // That the person is at the terminal says nothing of whether one can be sent.
  test('Claude is asked for the next where the person was only at the terminal', async ($, on) => {
    const { clock } = await asking($, on, () => PRESENT)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(62_000)
    expect((await callLedger($, { action: 'open', title: 'b' })).result).toContain('PushNotification')
  })

  // By its last turn a chat is the one the person used last, which gets their next question.
  for (const [what, between, drop, isUse] of [
    ['a turn that only has a notification sent', null, undefined, false],
    ['a turn that a message of the person’s came into', 'message', undefined, true],
    ['the turn after a waking that was not taken', null, 'stopped', true],
    ['the next turn after one that had a notification sent', 'turn', undefined, true],
    ['the first turn after a /clear, with the waking not begun,', 'clear', undefined, true],
  ] as const) {
    test(`${what} ${isUse ? 'is' : 'is not'} a use of the chat`, async ($, on) => {
      const signs: [string, string][] = []
      const { clock, woken } = await asking($, on, () => AWAY, undefined, undefined, { signs }, true, 0, drop)
      const used = () => (JSON.parse(signs.filter(([path]) => path.endsWith('/chats/s1.json')).at(-1)?.[1] ?? '{}') as { used?: number }).used
      const turn = async () => {
        await $.turn.start({ turnId: 't', text: '' } as never)
        await $.turn.complete({ turnId: 't', reason: 'answer', answer: '' } as never)
      }
      await turn()
      await callLedger($, { action: 'open', title: 'a' })
      await clock.advance(64_000)
      expect(woken).toHaveLength(1)
      const before = used()
      expect(before).toEqual(expect.any(Number))
      if (between === 'message') await $.prompt.submit({ text: 'go on', origin: { kind: 'composer' }, wait: true })
      if (between === 'turn') await turn()
      if (between === 'clear') {
        await $.session.end({ reason: 'clear', sessionId: 's1' } as never)
        await start($)
      }
      await clock.advance(4_000)
      await turn()
      await clock.advance(4_000)
      if (isUse) expect(used()).toBeGreaterThan(before ?? 0)
      else expect(used()).toBe(before)
    })
  }

  test('Claude is woken where the plugin’s own try is never answered', async ($, on) => {
    const { clock, pushed, woken, came } = await asking($, on, () => new Promise(() => undefined))
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(90_000)
    expect([pushed.length, woken.length]).toEqual([1, 1])
    expect(came()).toContain('Claude Code did not answer.')
  })

  test('a message of the person calls off the waking too, before Claude is asked and while the plugin tries', async ($, on) => {
    let say: (answer: unknown) => void = () => undefined
    let write: (() => Promise<unknown>) | null = null
    const { clock, pushed, woken } = await asking($, on, () => new Promise(resolve => (say = resolve)), new Set(), () => {
      const writing = write
      write = null
      void writing?.()
      return false
    })
    const writes = () => $.prompt.submit({ text: 'go on', origin: { kind: 'bridge' }, wait: true })
    write = writes
    expect((await callLedger($, { action: 'open', title: 'a' })).result).toMatch(/answers\.$/)
    expect((await callLedger($, { action: 'open', title: 'b' })).result).toContain('A decision waits for you: b · ')
    await writes()
    await clock.advance(5 * 60_000)
    expect(pushed).toEqual([])
    await callLedger($, { action: 'open', title: 'c' })
    await clock.advance(62_000)
    expect(pushed.length).toBe(1)
    await writes()
    say(AWAY)
    await clock.advance(30 * 60_000)
    expect(woken).toEqual([])
  })

  test('Claude is not woken for what was settled, printed, sent or turned off while the plugin tried', async ($, on) => {
    let say: (answer: unknown) => void = () => undefined
    let isSlow = true
    const settled = new Set<string>()
    const files: Record<string, string> = {}
    const { clock, pushed, woken } = await asking($, on, () => (isSlow ? new Promise(resolve => (say = resolve)) : AWAY), settled, () => false, { files })
    const meanwhile: Record<string, () => unknown> = {
      a: () => settled.add('a'),
      b: () => $.command.run({ command: 'ledger', args: 'decisions all', origin: { kind: 'bridge' }, presentation: { isFullscreen: false, columns: 80 } } as Parameters<Engine['command']['run']>[0]),
      c: async () => {
        const answered = say
        isSlow = false
        await claudeSends($, 'A decision waits for you: c · Type /ledger decisions')
        isSlow = true
        say = answered
      },
      d: () => (files[OFF_FILE] = ''),
    }
    for (const [title, happens] of Object.entries(meanwhile)) {
      const before = pushed.length
      await callLedger($, { action: 'open', title })
      await clock.advance(62_000)
      expect([title, pushed.length]).toEqual([title, before + 1])
      await happens()
      say(AWAY)
      await clock.advance(11 * 60_000)
      expect([title, woken.length]).toEqual([title, 0])
      settled.add(title)
    }
  })

  /** The person writes in the chat, from their phone. */
  const writes = ($: Engine) => $.prompt.submit({ text: 'go on', origin: { kind: 'bridge' }, wait: true })
  /** The person has the chat's decisions printed. */
  const prints = ($: Engine) =>
    $.command.run({ command: 'ledger', args: 'decisions all', origin: { kind: 'bridge' }, presentation: { isFullscreen: false, columns: 80 } } as Parameters<Engine['command']['run']>[0])

  test('one recorded after Claude was woken for another still waits, and it is woken for that later', async ($, on) => {
    const { clock, woken } = await asking($, on, () => AWAY)
    await $.turn.start({ turnId: 't', text: '' } as never)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(64_000)
    expect((await callLedger($, { action: 'open', title: 'b' })).result).toMatch(/answers\.$/)
    await claudeSends($, MESSAGE_A)
    await $.turn.complete({ turnId: 't', reason: 'answer', answer: '' } as never)
    await clock.advance(60 * 60_000)
    expect(woken.length).toBe(2)
    expect(woken[1]).toContain('A decision waits for you: b · ')
  })

  for (const message of [MESSAGE_A, 'Is it a? · Type /ledger decisions']) {
    test(`one that an agent recorded, for which nothing was asked, is not told by "${message}"`, async ($, on) => {
      const { clock, woken } = await asking($, on, () => AWAY)
      await callLedger($, { action: 'open', title: 'a' })
      await callLedger($, { action: 'open', title: 'b', agentId: 'a1' })
      await claudeSends($, message)
      await clock.advance(60 * 60_000)
      expect(woken.length).toBe(1)
      expect(woken[0]).toContain('A decision waits for you: b · ')
    })
  }

  test('the message of the last of several tells of all, in words of its own too, and that of the first only of the first', async ($, on) => {
    const { clock, woken } = await asking($, on, () => AWAY)
    const sends = ['2 decisions wait for you. Type /ledger decisions', 'Is it a, and b? Type /ledger decisions']
    for (const message of sends) {
      await callLedger($, { action: 'open', title: 'a' })
      await callLedger($, { action: 'open', title: 'b' })
      await claudeSends($, message)
      await clock.advance(30 * 60_000)
      expect([message, woken.length]).toEqual([message, 0])
    }
    await callLedger($, { action: 'open', title: 'a' })
    await callLedger($, { action: 'open', title: 'b' })
    await claudeSends($, MESSAGE_A)
    await clock.advance(30 * 60_000)
    expect(woken.length).toBe(1)
    expect(woken[0]).toContain('A decision waits for you: b · ')
  })

  test('it is not said that Claude was woken for what was sent or printed while the plugin tried', async ($, on) => {
    const answers: ((answer: unknown) => void)[] = []
    const { clock, woken, came } = await asking($, on, () => new Promise(resolve => answers.push(resolve)))
    const meanwhile = [
      async () => {
        const sending = claudeSends($, MESSAGE_A)
        await clock.settle()
        answers.pop()?.(AWAY)
        await sending
      },
      () => prints($),
    ]
    for (const happens of meanwhile) {
      await callLedger($, { action: 'open', title: 'a' })
      await clock.advance(62_000)
      await happens()
      answers.pop()?.(AWAY)
      await clock.advance(30 * 60_000)
      expect(woken).toEqual([])
      expect(came()).not.toContain('Claude is woken to send it.')
      expect(await said($)).not.toContain('No longer waiting')
    }
  })

  test('one that still waits after the plugin tried is said to be due until Claude is woken', async ($, on) => {
    let isTried = false
    const { clock, woken, came } = await asking($, on, () => ((isTried = true), AWAY), new Set(), () => (isTried ? new Promise<never>(() => undefined) : false))
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(64_000)
    expect([woken.length, came().at(-1)]).toEqual([0, 'Due.'])
    await clock.advance(30_000)
    expect([woken.length, came().at(-1)]).toEqual([1, 'Claude is woken to send it.'])
  })

  test('one that Claude sends though the person wrote goes out, and the next is asked for all the same', async ($, on) => {
    const { clock, pushed, woken, came } = await asking($, on, () => AWAY)
    await callLedger($, { action: 'open', title: 'a' })
    await writes($)
    expect(await claudeSends($, MESSAGE_A)).toEqual(AWAY as never)
    await clock.advance(2_000)
    expect(pushed).toEqual([MESSAGE_A])
    expect(came().slice(-2)).toEqual(['Called off: you wrote in the chat.', expect.stringContaining('Sent by Claude.')] as never)
    expect((await callLedger($, { action: 'open', title: 'b' })).result).toContain('A decision waits for you: b · ')
    expect(woken).toEqual([])
  })

  test('a message after Claude was woken calls that one off too, so that the next is asked for', async ($, on) => {
    const { clock, came } = await asking($, on, () => AWAY)
    await $.turn.start({ turnId: 't', text: '' } as never)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(64_000)
    await writes($)
    await claudeSends($, MESSAGE_A)
    expect((await callLedger($, { action: 'open', title: 'b' })).result).toContain('A decision waits for you: b · ')
    await $.turn.complete({ turnId: 't', reason: 'answer', answer: '' } as never)
    await clock.advance(2_000)
    expect(came()).toContain('Called off: you wrote in the chat.')
    expect(came().some(what => what.startsWith('Let go'))).toBe(false)
  })

  test('one called off while the plugin tries does not begin the ten minutes', async ($, on) => {
    const answers: ((answer: unknown) => void)[] = []
    const { clock, woken } = await asking($, on, () => new Promise(resolve => answers.push(resolve)))
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(62_000)
    await writes($)
    expect((await callLedger($, { action: 'open', title: 'b' })).result).toContain('A decision waits for you: b · ')
    answers[0]?.(AWAY)
    await clock.advance(4_000)
    expect((await callLedger($, { action: 'open', title: 'c' })).result).toContain('2 decisions wait for you. ')
    expect(woken).toEqual([])
  })

  test('one with a full stop or a quotation mark after it is known to be ours', async ($, on) => {
    const { clock, woken } = await asking($, on, () => AWAY)
    await callLedger($, { action: 'open', title: 'a' })
    await callLedger($, { action: 'open', title: 'b' })
    // Still that of the first, word for word.
    await claudeSends($, `"${MESSAGE_A}."`)
    await clock.advance(64_000)
    expect(woken).toEqual([])
    await clock.advance(10 * 60_000)
    expect(woken.length).toBe(1)
    expect(woken[0]).toContain('A decision waits for you: b · ')
  })

  for (const [how, answered] of [
    ['that the person is at the terminal', () => PRESENT],
    ['that nothing can send one', () => ({ result: { pushSent: false, disabledReason: 'no_transport' } })],
    ['with a failure', () => Promise.reject(new Error('no answer'))],
  ] as const) {
    test(`one that Claude sent while the plugin tried counts, though that try is answered ${how}`, async ($, on) => {
      let say: (answer: unknown) => void = () => undefined
      let isSlow = true
      const { clock, woken, came } = await asking($, on, () => (isSlow ? new Promise(resolve => (say = resolve)) : AWAY))
      await callLedger($, { action: 'open', title: 'a' })
      await clock.advance(62_000)
      isSlow = false
      await claudeSends($, MESSAGE_A)
      say(answered())
      await clock.advance(4_000)
      expect(came()).not.toContain('Is tried again in a minute.')
      expect((await callLedger($, { action: 'open', title: 'b' })).result).toMatch(/answers\.$/)
      await clock.advance(30 * 60_000)
      expect(woken.length).toBe(1)
      expect(woken[0]).toContain('A decision waits for you: b · ')
    })
  }

  test('one that nobody was asked for before the waking is told once Claude sends it', async ($, on) => {
    const { clock, woken, came } = await asking($, on, () => AWAY)
    await $.turn.start({ turnId: 't', text: '' } as never)
    await callLedger($, { action: 'open', title: 'a', agentId: 'a1' })
    await clock.advance(64_000)
    await claudeSends($, MESSAGE_A)
    await $.turn.complete({ turnId: 't', reason: 'answer', answer: '' } as never)
    await clock.advance(30 * 60_000)
    expect(woken.length).toBe(1)
    expect(came().at(-1)).toMatch(/^Sent by Claude\./)
  })

  test('of two that Claude was woken for, only the one it did not send is let go', async ($, on) => {
    const { clock, woken } = await asking($, on, () => AWAY)
    await $.turn.start({ turnId: 't', text: '' } as never)
    const [a, b] = [await callLedger($, { action: 'open', title: 'a' }), await callLedger($, { action: 'open', title: 'b' })].map(({ result }) => /D-\w+/.exec(String(result))?.[0])
    await clock.advance(64_000)
    expect(woken.length).toBe(1)
    await claudeSends($, MESSAGE_A)
    await $.turn.complete({ turnId: 't', reason: 'answer', answer: '' } as never)
    expect(await said($)).toContain(` ${b}: Let go: `)
    expect(await said($)).not.toContain(`${a}, ${b}: Let go: `)
  })

  test('one settled while the plugin tries does not begin the ten minutes, and one printed beside another does not end them', async ($, on) => {
    let say: (answer: unknown) => void = () => undefined
    const settled = new Set<string>()
    const { clock, woken } = await asking($, on, () => new Promise(resolve => (say = resolve)), settled)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(62_000)
    settled.add('a')
    say(AWAY)
    await clock.advance(2_000)
    expect((await callLedger($, { action: 'open', title: 'b' })).result).toContain('A decision waits for you: b · ')
    await callLedger($, { action: 'open', title: 'c' })
    await clock.advance(64_000)
    // Only c is printed, and b still waits.
    settled.add('b')
    await prints($)
    settled.delete('b')
    say(AWAY)
    await clock.advance(2_000)
    expect(woken.length).toBe(1)
    expect((await callLedger($, { action: 'open', title: 'd' })).result).toMatch(/answers\.$/)
  })

  test('a message that calls off only a later one leaves the ten minutes of the one before', async ($, on) => {
    const { clock, woken } = await asking($, on, () => AWAY)
    await $.turn.start({ turnId: 't', text: '' } as never)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(64_000)
    await $.turn.complete({ turnId: 't', reason: 'answer', answer: '' } as never)
    expect(woken.length).toBe(1)
    await callLedger($, { action: 'open', title: 'b' })
    await writes($)
    expect((await callLedger($, { action: 'open', title: 'c' })).result).toMatch(/answers\.$/)
  })

  test('a prompt that is not taken is let go, and said to be', async ($, on) => {
    const { clock, woken, came } = await asking($, on, () => AWAY, new Set(), () => false, {}, true, 0, 'a hook of theirs')
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(30 * 60_000)
    expect(woken.length).toBe(1)
    expect(came().at(-1)).toBe('Let go: Claude could not be woken: a hook of theirs')
  })

  for (const [how, drop, submits] of [
    ['is not taken', 'the session was stopped', () => undefined],
    ['fails', undefined, () => Promise.reject(new Error('no answer'))],
  ] as const) {
    test(`a prompt that ${how} does not begin the ten minutes, so that the next is asked for`, async ($, on) => {
      const { clock, woken, came } = await asking($, on, () => AWAY, new Set(), () => false, {}, true, 0, drop, submits)
      await callLedger($, { action: 'open', title: 'a' })
      await clock.advance(64_000)
      expect(woken.length).toBe(1)
      expect(came().at(-1)).toMatch(/^Let go: Claude could not be woken: /)
      expect((await callLedger($, { action: 'open', title: 'b' })).result).toContain('A decision waits for you: b · ')
    })
  }

  // It may be read only after Claude followed the first request, and cannot be taken back.
  test('what wakes Claude names the decisions, and asks for nothing where they were told of meanwhile', async ($, on) => {
    const { clock, woken } = await asking($, on, () => AWAY)
    await $.turn.start({ turnId: 't', text: '' } as never)
    const ids = [await callLedger($, { action: 'open', title: 'a' }), await callLedger($, { action: 'open', title: 'b' })].map(({ result }) => /D-\w+/.exec(String(result))?.[0])
    await clock.advance(64_000)
    expect(woken.length).toBe(1)
    expect(woken[0]).toContain(`for ${ids.join(', ')}, since`)
    expect(woken[0]).toContain('then nothing is to be done')
  })

  // The plugin tries each minute then, and none goes out by that.
  test('Claude is asked for the next while the person is at the terminal', async ($, on) => {
    const { clock, pushed } = await asking($, on, () => PRESENT)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(70_000)
    expect(pushed.length).toBe(1)
    expect((await callLedger($, { action: 'open', title: 'b' })).result).toContain('2 decisions wait for you. ')
  })

  test('one that Claude sends of several, of which only one was called off, begins the ten minutes', async ($, on) => {
    const settled = new Set<string>()
    const { came, clock } = await asking($, on, () => AWAY, settled)
    await callLedger($, { action: 'open', title: 'a' })
    await callLedger($, { action: 'open', title: 'b' })
    // Only b is printed, and a still waits.
    settled.add('a')
    await prints($)
    settled.delete('a')
    await claudeSends($, '2 decisions wait for you. Type /ledger decisions')
    await clock.advance(2_000)
    expect(came()).toContain('Called off: you had it printed.')
    expect((await callLedger($, { action: 'open', title: 'c' })).result).toMatch(/answers\.$/)
  })

  test('a turn that ends before the prompt that wakes Claude is in lets nothing go', async ($, on) => {
    let enters = (): void => undefined
    const { clock, woken, came } = await asking($, on, () => AWAY, new Set(), () => false, {}, true, 0, undefined, () => new Promise<void>(resolve => (enters = resolve)))
    await $.turn.start({ turnId: 't', text: '' } as never)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(64_000)
    expect(woken.length).toBe(1)
    await $.turn.complete({ turnId: 't', reason: 'answer', answer: '' } as never)
    enters()
    await clock.advance(2_000)
    expect(came().at(-1)).toBe('Claude is woken to send it.')
  })

  /** Claude Code holds back the prompts that wake Claude until `enters` lets them in, as in a long tool call. */
  const holdingBack = async ($: Engine, on: On, machine: Partial<Machine> = {}) => {
    const held: { enters: () => void; fails: (error: Error) => void }[] = []
    const submits = () => new Promise<void>((enters, fails) => held.push({ enters, fails }))
    return { ...(await asking($, on, () => AWAY, new Set(), () => false, machine, true, 0, undefined, submits)), held }
  }

  test('of two, the one left over waits ten minutes after Claude sent the other while the plugin tried', async ($, on) => {
    let say: (answer: unknown) => void = () => undefined
    let isSlow = true
    const { clock, woken, came } = await asking($, on, () => (isSlow ? new Promise(resolve => (say = resolve)) : AWAY))
    await callLedger($, { action: 'open', title: 'a' })
    await callLedger($, { action: 'open', title: 'b', agentId: 'a1' })
    await clock.advance(62_000)
    isSlow = false
    await claudeSends($, MESSAGE_A)
    say(AWAY)
    await clock.advance(9 * 60_000)
    expect(woken).toEqual([])
    // Not in a minute, so that is not said either.
    expect(came().at(-1)).toBe('Waits for its minute, or for ten after the one before it.')
    await clock.advance(70_000)
    expect(woken.length).toBe(1)
    expect(woken[0]).toContain('A decision waits for you: b · ')
  })

  /** For tests that go through many minutes, a look at a time: on a busy computer they take longer than a test is given. */
  const LONG = { timeoutMs: 30_000 }

  test('while a prompt that wakes Claude is not in, no other is sent, and the ten minutes begin as it enters', LONG, async ($, on) => {
    const { clock, woken, came, held } = await holdingBack($, on)
    await $.turn.start({ turnId: 't', text: '' } as never)
    await callLedger($, { action: 'open', title: 'a', agentId: 'a1' })
    await clock.advance(10 * 60_000)
    await callLedger($, { action: 'open', title: 'b', agentId: 'a1' })
    await clock.advance(90_000)
    expect(woken.length).toBe(1)
    expect(came().some(what => what.startsWith('Let go'))).toBe(false)
    // Claude would read both requests one after the other.
    expect((await callLedger($, { action: 'open', title: 'c' })).result).toMatch(/answers\.$/)
    held[0]?.enters()
    await clock.settle()
    expect((await callLedger($, { action: 'open', title: 'd' })).result).toMatch(/answers\.$/)
    await clock.advance(9 * 60_000)
    expect(woken.length).toBe(1)
    await clock.advance(70_000)
    expect(woken.length).toBe(2)
    expect(woken[1]).toContain('3 decisions wait for you. ')
    expect(came()).toContain('Let go: it was not sent, though Claude was woken for it.')
  })

  test('a prompt that is not in yet holds back the next also where the person wrote since', async ($, on) => {
    const { clock, woken, held } = await holdingBack($, on)
    await $.turn.start({ turnId: 't', text: '' } as never)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(64_000)
    await writes($)
    expect((await callLedger($, { action: 'open', title: 'b' })).result).toMatch(/answers\.$/)
    await clock.advance(2 * 60_000)
    expect(woken.length).toBe(1)
    // Claude reads the first now, though it was called off.
    held[0]?.enters()
    await clock.advance(2 * 60_000)
    expect(woken.length).toBe(1)
  })

  for (const [how, frees] of [
    ['fails', async (_$: Engine, fails: (error: Error) => void) => fails(new Error('no answer'))],
    ['is not in as its turn ends', ($: Engine) => $.turn.complete({ turnId: 't', reason: 'answer', answer: '' } as never)],
  ] as const) {
    test(`a prompt that ${how} holds back the next no longer, and is noted`, LONG, async ($, on) => {
      const { clock, woken, came, held } = await holdingBack($, on)
      await $.turn.start({ turnId: 't', text: '' } as never)
      await callLedger($, { action: 'open', title: 'a' })
      await clock.advance(10 * 60_000)
      await callLedger($, { action: 'open', title: 'b' })
      await clock.advance(90_000)
      expect(woken.length).toBe(1)
      await frees($, held[0]?.fails ?? (() => undefined))
      // Another turn may go on for long.
      await $.turn.start({ turnId: 'u', text: '' } as never)
      await clock.advance(30_000)
      expect(woken.length).toBe(2)
      expect(woken[1]).toContain('A decision waits for you: b · ')
      expect(came().some(what => /^Let go: (Claude could not be woken: |the prompt that was to wake Claude did not reach it)/.test(what))).toBe(true)
    })
  }

  test('a prompt that never enters an idle chat holds back the next no longer than the ten minutes', LONG, async ($, on) => {
    const { clock, woken } = await holdingBack($, on)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(10 * 60_000)
    await callLedger($, { action: 'open', title: 'b' })
    await clock.advance(100_000)
    expect(woken.length).toBe(2)
  })

  // `claude --bg`: its decisions wait for the person as any other does.
  test('Claude is asked, and woken, in a session in the background', async ($, on) => {
    const { clock, woken } = await asking($, on, () => AWAY, new Set(), () => false, { env: { CLAUDE_JOB_DIR: '/home/pat/.claude/jobs/3f0c12ab' } })
    expect((await callLedger($, { action: 'open', title: 'a' })).result).toContain(`\n${MESSAGE_A}\n`)
    await clock.advance(64_000)
    expect(woken.length).toBe(1)
  })

  for (const [reason, why] of [
    ['clear', 'the chat was cleared'],
    ['resume', 'another conversation took its place'],
  ] as const) {
    /** The chat goes on under another ID, and what is kept of the old one is given. */
    const goesOn = async ($: Engine, ids: { now: string }) => {
      await $.session.end({ sessionId: 's1', reason } as Parameters<Engine['session']['end']>[0])
      ids.now = 's2'
    }
    /** What was last kept of the old chat's. */
    const lastOfOld = (signs: readonly [string, string][]): string => {
      const [, text] = signs.filter(([path]) => path.endsWith('notifications/s1.json')).at(-1) ?? ['', '[]']
      return (JSON.parse(text) as { what: string }[]).at(-1)?.what ?? ''
    }

    test(`after a ${reason} nothing of the old conversation wakes Claude, and that is noted there`, async ($, on) => {
      const ids = { now: 's1' }
      const signs: [string, string][] = []
      const { clock, pushed, woken } = await asking($, on, () => AWAY, new Set(), () => false, { id: () => ids.now, signs })
      await callLedger($, { action: 'open', title: 'a' })
      await goesOn($, ids)
      await clock.advance(30 * 60_000)
      expect([pushed.length, woken.length]).toEqual([0, 0])
      expect(lastOfOld(signs)).toBe(`Called off: ${why}.`)
      // One of the new conversation is seen to as ever.
      expect((await callLedger($, { action: 'open', title: 'b' })).result).toContain('A decision waits for you: b · ')
      await clock.advance(64_000)
      expect(woken.length).toBe(1)
    })

    test(`nor does it where the plugin tries as the ${reason} comes`, async ($, on) => {
      const ids = { now: 's1' }
      const signs: [string, string][] = []
      let say: (answer: unknown) => void = () => undefined
      const { clock, pushed, woken } = await asking($, on, () => new Promise(resolve => (say = resolve)), new Set(), () => false, { id: () => ids.now, signs })
      await callLedger($, { action: 'open', title: 'a' })
      await clock.advance(62_000)
      expect(pushed.length).toBe(1)
      await goesOn($, ids)
      say(AWAY)
      await clock.advance(30 * 60_000)
      expect(woken).toEqual([])
      expect(signs.some(([path, text]) => path.endsWith('notifications/s1.json') && text.includes(`Called off: ${why}.`))).toBe(true)
    })

    test(`a prompt that was not in before a ${reason} holds back none of the new conversation`, async ($, on) => {
      const ids = { now: 's1' }
      const { clock, woken } = await holdingBack($, on, { id: () => ids.now })
      await $.turn.start({ turnId: 't', text: '' } as never)
      await callLedger($, { action: 'open', title: 'a' })
      await clock.advance(64_000)
      await goesOn($, ids)
      expect((await callLedger($, { action: 'open', title: 'b' })).result).toContain('A decision waits for you: b · ')
      await clock.advance(64_000)
      expect(woken.length).toBe(2)
      expect(woken[1]).toContain('A decision waits for you: b · ')
    })
  }

  test('the person is told step by step how far one got', async ($, on) => {
    const { clock } = await asking($, on, () => ({ ...PRESENT, text: 'Not sent: you are here.' }))
    expect(await said($)).toContain('recorded no decision')
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(62_000)
    const steps = (await said($)).split('\n').filter(line => line.startsWith('- '))
    expect(steps.map(line => line.replace(/^.*?D-\w+: /, ''))).toEqual([
      'Recorded.',
      'Claude was asked to send it.',
      'Waits for its minute, or for ten after the one before it.',
      'Due.',
      'Tried by the plugin, to see whether you are at the terminal.',
      'Claude Code answered: Not sent: you are here.',
      'Is tried again in a minute.',
    ])
  })

  test('one that Claude Code never answers is seen to be with it, and one called off is said to be', async ($, on) => {
    const { clock, came } = await asking($, on, () => new Promise(() => undefined))
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(62_000)
    expect(came().at(-1)).toBe('Tried by the plugin, to see whether you are at the terminal.')
    await callLedger($, { action: 'open', title: 'b' })
    await $.prompt.submit({ text: 'go on', origin: { kind: 'bridge' }, wait: true })
    await clock.advance(2_000)
    expect(came().at(-1)).toBe('Called off: you wrote in the chat.')
    expect(came()).toContain('Tried by the plugin, to see whether you are at the terminal.')
  })

  test('one of two that is settled is said to be, and tries that repeat push nothing out', async ($, on) => {
    const settled = new Set<string>()
    const { clock, came } = await asking($, on, () => PRESENT, settled)
    await callLedger($, { action: 'open', title: 'a' })
    await callLedger($, { action: 'open', title: 'b' })
    settled.add('a')
    await clock.advance(130_000)
    expect(came()).toContain('Not sent: answered or settled meanwhile.')
    const before = came().length
    await clock.advance(30 * 60_000)
    expect(came().length).toBe(before)
    expect(came()[0]).toBe('Recorded.')
  })

  test('one that the person was present for is tried again, however long the answer took', async ($, on) => {
    let say: (answer: unknown) => void = () => undefined
    const { clock, pushed } = await asking($, on, () => new Promise(resolve => (say = resolve)))
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(80_000)
    say(PRESENT)
    await clock.advance(70_000)
    expect(pushed.length).toBe(2)
  })

  test('one of a session with nobody at it is told of once somebody comes to it', async ($, on) => {
    const { clock, pushed } = await asking($, on, () => AWAY, new Set(), () => false, {}, false)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(5 * 60_000)
    expect(pushed).toEqual([])
    await $.session.attach({ surface: 'desktop', clientId: 'desktop-2' })
    await clock.advance(70_000)
    expect(pushed.length).toBe(1)
  })

  test('what a chat noted before the plugin was loaded again is said, and of another chat nothing', async ($, on) => {
    const steps = JSON.stringify([{ at: 1, decisions: ['D-AAAA'], what: 'Handed to Claude Code.' }])
    let id = 's1'
    await asking($, on, () => AWAY, new Set(), () => false, { files: { '/home/pat/.claude/ledger-pane/notifications/s1.json': steps }, id: () => id })
    expect(await said($)).toContain('D-AAAA: Handed to Claude Code.')
    await callLedger($, { action: 'open', title: 'a' })
    expect(await said($)).toMatch(/D-AAAA: Handed[^]*Recorded/)
    await $.session.end({ sessionId: 's1', reason: 'resume' } as Parameters<Engine['session']['end']>[0])
    id = 's2'
    expect(await said($)).toContain('recorded no decision')
  })

  test('one is sent though the ledger never answers again', async ($, on) => {
    let isHanging = false
    const { clock, pushed, came } = await asking($, on, () => AWAY, new Set(), () => (isHanging ? new Promise<never>(() => undefined) : false))
    await callLedger($, { action: 'open', title: 'a' })
    isHanging = true
    await clock.advance(90_000)
    expect(pushed.length).toBe(1)
    expect(came()).toContain('The ledger did not answer, so this goes by what is known of it.')
  })

  test('a file that is never written, or never found, keeps neither a later step nor the notification', async ($, on) => {
    let hanging: 'write' | 'exists' | null = null
    const touching = (path: string, doing: 'write' | 'exists'): Promise<void> =>
      doing === hanging && /notifications/.test(path) ? new Promise(() => undefined) : Promise.resolve()
    const { clock, pushed } = await asking($, on, () => AWAY, new Set(), () => false, { touching })
    await callLedger($, { action: 'open', title: 'a' })
    hanging = 'exists'
    await clock.advance(82_000)
    hanging = 'write'
    await clock.advance(90_000)
    expect(pushed.length).toBe(1)
    expect(await said($)).toContain('Claude Code answered')
  })

  test('what waited as the plugin was loaded again is said to wait no more', async ($, on) => {
    const waited = [
      ['D-AAAA', 'Is tried again in a minute.'],
      ['D-BBBB', 'Recorded.'],
      ['D-CCCC', 'Waits for its minute, or for ten after the one before it.'],
      ['D-DDDD', 'Due.'],
      ['D-FFFF', 'Claude was asked to send it.'],
      ['D-GGGG', 'Tried by the plugin, to see whether you are at the terminal.'],
      ['D-HHHH', 'Claude is woken to send it.'],
      ['D-EEEE', 'Handed to Claude Code.'],
    ]
    const steps = JSON.stringify(waited.map(([id, what]) => ({ at: 1, decisions: [id], what })))
    await asking($, on, () => AWAY, new Set(), () => false, { files: { '/home/pat/.claude/ledger-pane/notifications/s1.json': steps } })
    expect(await said($)).toContain('No longer waiting: D-AAAA, D-BBBB, D-CCCC, D-DDDD, D-FFFF, D-GGGG, D-HHHH. ')
  })

  test('one that is being sent is not said to wait no more', async ($, on) => {
    let isHanging = false
    const { clock } = await asking($, on, () => AWAY, new Set(), () => (isHanging ? new Promise<never>(() => undefined) : false))
    await callLedger($, { action: 'open', title: 'a' })
    isHanging = true
    await clock.advance(64_000)
    const words = await said($)
    expect(words).toMatch(/: Due\.$/)
  })

  test('of two, only the one that still waits is tried again where sending failed', async ($, on) => {
    const settled = new Set<string>()
    const failing = () => {
      throw new Error('no such tool')
    }
    const { clock } = await asking($, on, failing, settled)
    await callLedger($, { action: 'open', title: 'a' })
    await callLedger($, { action: 'open', title: 'b' })
    settled.add('a')
    await clock.advance(64_000)
    expect(await said($)).toMatch(/- .*?: Is tried again in a minute\.$/)
    expect(await said($)).not.toMatch(/D-\w+, D-\w+: (Failed|Is tried)/)
  })

  test('that the last steps cannot be read is said where their file never answers', async ($, on) => {
    let isHanging = false
    const touching = (path: string): Promise<void> => (isHanging && /notifications\//.test(path) ? new Promise(() => undefined) : Promise.resolve())
    const { clock } = await asking($, on, () => AWAY, new Set(), () => false, { touching })
    isHanging = true
    let words = ''
    void said($).then(text => (words = text))
    await clock.advance(22_000)
    expect(words).toContain('could not be read: their file did not answer')
  })

  // Some builds of Claude Code end a hook after 10 seconds.
  test('Claude hears within 10 seconds what came of whatever it asked for, though the ledger is read no more', async ($, on) => {
    const clock = mock.clock(on)
    let isHanging = false
    let isSlow = false
    let write: () => void = () => undefined
    world(on, sql => {
      if (isItemsLoad(sql)) return isHanging ? new Promise<never>(() => undefined) : ''
      const done = sql.includes('CREATE TEMP TABLE given') ? '[{"settled":1,"status":"resolved","resolution":null}]' : sql.includes("'edited',") ? '[{"outcome":"edited"}]' : null
      if (done === null) return unasked(sql)
      return isSlow ? new Promise<string>(resolve => (write = () => resolve(done))) : done
    })
    await start($)
    await callLedger($, { action: 'open', title: 'a' })
    isHanging = true
    const said = async (input: Readonly<Record<string, unknown>>): Promise<string> => {
      let words = 'nothing yet'
      void callLedger($, input).then(({ result, deny }) => (words = String(result ?? deny)))
      await clock.advance(7_000)
      write()
      await clock.advance(2_000)
      return words
    }
    for (const project of [undefined, ROOT]) {
      const where = project === undefined ? {} : { project }
      expect(await said({ action: 'edit', id: 'D-AAAA', title: 'b', ...where })).toBe('Edited D-AAAA; it keeps its id.')
      expect(await said({ action: 'resolve', id: 'D-AAAA', resolution: 'yes', ...where })).toBe('Resolved D-AAAA.')
      expect(await said({ action: 'drop', id: 'D-AAAA', reason: 'gone', ...where })).toBe('Dropped D-AAAA.')
    }
    expect(await said({ action: 'open', title: 'c' })).toMatch(/^Opened D-/)
    // The write takes its time too, and all of it together no longer.
    isSlow = true
    expect(await said({ action: 'drop', id: 'D-AAAA', reason: 'gone', project: ROOT })).toBe('Dropped D-AAAA.')
    expect(await said({ action: 'drop', id: 'D-AAAA', reason: 'gone', project: '/work/late' })).toContain('it is not known whether it has the project /work/late')
  })

  test('one goes on under the chat it was recorded in, and what other chats noted stays', async ($, on) => {
    let id = 's1'
    const signs: [string, string][] = []
    const old = '/home/pat/.claude/ledger-pane/notifications/s0.json'
    const { clock } = await asking($, on, () => PRESENT, new Set(), () => false, { id: () => id, signs, files: { [old]: JSON.stringify([{ at: 1, decisions: ['D-AAAA'], what: 'Due.' }]) } })
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(62_000)
    await $.session.end({ sessionId: 's1', reason: 'resume' } as Parameters<Engine['session']['end']>[0])
    id = 's2'
    await clock.advance(5 * 60_000)
    expect(signs.some(([path]) => path.endsWith('/notifications/s2.json'))).toBe(false)
    expect(await said($)).toContain('recorded no decision')
    // One of this chat is told of together with it, and each chat hears of its own.
    await callLedger($, { action: 'open', title: 'b' })
    await clock.advance(5 * 60_000)
    const here = await said($)
    expect(here).toContain('Claude Code answered')
    expect(here).not.toContain('No longer waiting')
    expect(here).not.toMatch(/D-\w+, D-/)
    id = 's0'
    expect(await said($)).toContain('D-AAAA: Due.')
  })

  test('the steps of a chat that noted none for a week go', async ($, on) => {
    let id = 's1'
    const old = '/home/pat/.claude/ledger-pane/notifications/s0.json'
    const files = { [old]: JSON.stringify([{ at: 1, decisions: ['D-AAAA'], what: 'Due.' }]) }
    const { clock } = await asking($, on, () => AWAY, new Set(), () => false, { id: () => id, files }, true, 8 * 24 * 60 * 60_000)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(4_000)
    id = 's0'
    expect(await said($)).toContain('recorded no decision')
  })

  test('one recorded once the ledger answers no more is sent, and Claude is not kept waiting for ever', async ($, on) => {
    let isHanging = false
    const { clock, pushed } = await asking($, on, () => AWAY, new Set(), () => (isHanging ? new Promise<never>(() => undefined) : false))
    isHanging = true
    let result: unknown = null
    void callLedger($, { action: 'open', title: 'a' }).then(answer => (result = answer.result))
    await clock.advance(90_000)
    expect(pushed).toEqual(['A decision waits for you: a · Type /ledger decisions'])
    expect(result).toMatch(/^Opened D-/)
  })

  // In a chat of days none ever came, while in each new one they did.
  test('one is sent though another look of the plugin never ends', async ($, on) => {
    let isHanging = false
    const stating = (): Promise<void> => (isHanging ? new Promise(() => undefined) : Promise.resolve())
    const { clock, pushed } = await asking($, on, () => AWAY, new Set(), () => false, { stating })
    await callLedger($, { action: 'open', title: 'a' })
    // One look that never ends, and with it all that would come after it.
    isHanging = true
    await clock.advance(4_000)
    isHanging = false
    await clock.advance(70_000)
    expect(pushed.length).toBe(1)
  })

  test('one that always fails is let go after a few tries', async ($, on) => {
    const failing = () => {
      throw new Error('no such tool')
    }
    const { clock, pushed } = await asking($, on, failing)
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(30 * 60_000)
    expect(pushed.length).toBe(5)
    // Another has its own tries.
    await callLedger($, { action: 'open', title: 'b' })
    await clock.advance(3 * 60_000 + 10_000)
    await callLedger($, { action: 'open', title: 'c' })
    await clock.advance(30 * 60_000)
    expect(pushed.length).toBeGreaterThan(10)
  })

  test('who writes while one is being sent is not told again', async ($, on) => {
    let say: (answer: unknown) => void = () => undefined
    const { clock, pushed } = await asking($, on, () => new Promise(resolve => (say = resolve)))
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(62_000)
    expect(pushed.length).toBe(1)
    await $.prompt.submit({ text: 'go on', origin: { kind: 'bridge' }, wait: true })
    say(PRESENT)
    await clock.advance(10 * 60_000)
    expect(pushed.length).toBe(1)
  })

  test('who writes while the ledger is read for one is not told', async ($, on) => {
    let write: (() => void) | null = null
    const { clock, pushed } = await asking($, on, () => AWAY, new Set(), () => {
      write?.()
      write = null
      return false
    })
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(50_000)
    write = () => void $.prompt.submit({ text: 'go on', origin: { kind: 'bridge' }, wait: false })
    await clock.advance(5 * 60_000)
    expect(write).toBeNull()
    expect(pushed).toEqual([])
  })

  test('nobody is told of what they had printed', async ($, on) => {
    const { clock, pushed } = await asking($, on, () => AWAY)
    await callLedger($, { action: 'open', title: 'a' })
    await $.command.run({ command: 'ledger', args: 'decisions all', origin: { kind: 'bridge' }, presentation: { isFullscreen: false, columns: 80 } } as Parameters<Engine['command']['run']>[0])
    await clock.advance(70_000)
    expect(pushed).toEqual([])
  })

  test('nobody is told who wrote since, of what is settled, or who turned them off', async ($, on) => {
    const { clock, pushed } = await asking($, on, () => AWAY, new Set(['b']))
    await callLedger($, { action: 'open', title: 'a' })
    await clock.advance(10_000)
    await $.prompt.submit({ text: 'go on', origin: { kind: 'composer' }, wait: true })
    await clock.advance(70_000)
    expect(pushed).toEqual([])
    await callLedger($, { action: 'open', title: 'b' })
    await clock.advance(70_000)
    expect(pushed).toEqual([])
    const typed = async (args: string) =>
      (await $.command.run({ command: 'ledger', args, origin: { kind: 'composer' }, presentation: { isFullscreen: false, columns: 80 } } as Parameters<Engine['command']['run']>[0])).text
    expect(await typed('notifications')).toContain('Notifications are on')
    expect(await typed('notifications off')).toContain('Notifications are off')
    expect(await typed('notifications')).toContain('Notifications are off')
    await callLedger($, { action: 'open', title: 'c' })
    await clock.advance(70_000)
    expect(pushed).toEqual([])
    expect(await typed('notifications on')).toContain('Notifications are on')
    await callLedger($, { action: 'open', title: 'd' })
    await clock.advance(70_000)
    expect(pushed.length).toBe(1)
  })
})

describe('turned off', () => {
  const SWITCH = '/home/pat/.claude/ledger-pane/off'
  const typed = async ($: Engine, args: string): Promise<string> => {
    const said = await $.command.run({
      command: 'ledger',
      args,
      origin: { kind: 'composer' },
      presentation: { isFullscreen: false, columns: 80 },
    } as Parameters<Engine['command']['run']>[0])

    return (said as { text: string }).text
  }

  test('it gives and records nothing, and says how it comes on again', async ($, on) => {
    const pane: PaneSurface = { isUp: true, painted: [] }
    on('ui.close', () => {
      pane.isUp = false
      return { value: undefined }
    })
    const submitted: unknown[] = []
    on('prompt.submit', (_$, e) => {
      submitted.push(e.context)
      return { text: e.text }
    })
    on('prompt.compose', () => ({ sections: [] }))
    on('tool.call', { tool: 'Bash' }, () => ({ result: { stdout: 'Created issue: ha-1', stderr: '', interrupted: false } }))
    const calls = world(on, empty, undefined, undefined, pane, { files: { [SWITCH]: '' } })
    await start($)
    expect(calls.offered).toEqual(['/ledger'])
    expect(pane.isUp).toBe(false)
    await $.tool.call({ tool: 'Bash', command: 'bd create "x"' } as unknown as Parameters<Engine['tool']['call']>[0])
    await $.prompt.submit({ text: 'go on' } as Parameters<Engine['prompt']['submit']>[0])
    await $.session.attach({ clientId: 'c1' } as Parameters<Engine['session']['attach']>[0])
    await $.session.end({ sessionId: 's1', reason: 'other' } as Parameters<Engine['session']['end']>[0])
    expect(submitted).toEqual([undefined])
    expect(calls.sql).toEqual([])
    expect(calls.bd).toEqual([])
    expect(await typed($, '')).toContain('/ledger on')
    expect(pane.isUp).toBe(false)
    expect(await typed($, 'on')).toContain('/reload-plugins')
    // As a reload does, which runs the start of the session anew.
    await start($)
    expect(calls.offered).toContain(TOOL.replace('mcp__ledger-pane__', ''))
    expect(calls.sql.length > 0).toBe(true)
  })

  test('/ledger off holds from the next start on, and deletes nothing', async ($, on) => {
    const calls = world(on, empty)
    await start($)
    expect(await typed($, 'off')).toContain('Nothing recorded is deleted')
    calls.offered.length = 0
    await start($)
    expect(calls.offered).toEqual(['/ledger'])
    expect(await typed($, 'off')).toContain('is turned off')
    expect(calls.deleted.filter(path => !path.includes('/chats/'))).toEqual([])
  })
})

describe('the questions for the agent in the pane', () => {
  const QUESTION = JSON.stringify({ row: 'question', project: ROOT, id: 'Q-4KD2' })
  const said = (who: string, words: string) => ({ who, words, isAsking: 0, at: '2026-10-25T12:00:00.000Z' })
  const waiting = {
    project: ROOT,
    id: 'Q-4KD2',
    topic: null,
    said: [said('person', 'Why two copies?')],
    // As the database prints them.
    isUrgent: 0,
    waits: 1,
    isNew: 0,
    bead: null as string | null,
    planRow: null,
    toldTo: null as string | null,
    told: 0,
    isTold: 0,
    isHeld: 0,
    createdAt: '2026-10-25T12:00:00.000Z',
    closedAt: null,
  }

  /** Opens the pane at the questions, with this one in the ledger; what is written of it is not carried out. */
  const listed = async ($: Engine, on: On, held: Record<string, unknown> = waiting, bd: (argv: readonly string[]) => string | Promise<string> = () => 'ws-9\n', env: Record<string, string> = {}) => {
    mock.clock(on)
    const toasts: string[] = []
    on('ui.toast', (_$, e) => {
      toasts.push(e.text)
      return { value: undefined }
    })
    const calls = world(
      on,
      sql => {
        if (sql.includes('AS questions;')) return JSON.stringify([{ is_on: 0, held: 0, questions: JSON.stringify([held]) }])
        return sql.startsWith('UPDATE questions') ? '[{"id":"Q-4KD2"}]' : unasked(sql)
      },
      bd,
      undefined,
      undefined,
      { files: {}, env },
    )
    await start($)
    const ui = await openPane($)
    await ui.press({ key: 'switch-questions' })
    const written = (words: string) => calls.sql.filter(sql => sql.includes(words))
    return { calls, toasts, ui, written, held }
  }
  const type = ($: Engine, text: string) => $.ui.input({ plugin: 'ledger-pane', key: 'asking', text })

  test('are listed apart, and one is put down in the topic shown', async ($, on) => {
    const { toasts, ui, written } = await listed($, on)
    expect((await ui.find({ key: QUESTION }))?.text).toMatch(/\? Q-4KD2 Why two copies\?/)
    expect(await ui.find({ key: JSON.stringify({ row: 'session', project: ROOT, session: 'S-0001' }) })).toBeUndefined()
    await ui.press({ key: 'ask-agent' })
    await type($, '  ')
    expect(written('INSERT INTO questions')).toEqual([])
    await ui.press({ key: 'ask-agent' })
    await type($, '! Is it signed?')
    const [put] = written('INSERT INTO questions')
    expect(put).toContain('"words":"Is it signed?","isUrgent":true')
    expect(put).toContain('"topic":null')
    expect(toasts.at(-1)).toMatch(/^Q-\w{4} is put down\. This chat gets it, at once\.$/)
    expect(await ui.find({ key: 'asking' })).toBeUndefined()
    // Back at the items, the same key is there too.
    await ui.press({ key: 'switch-questions' })
    expect(await ui.find({ key: 'ask-agent' })).toBeDefined()
    await ui.unmount()
  })

  test('in the background nobody is told that this chat gets one, until somebody has come to it', async ($, on) => {
    const { toasts, ui } = await listed($, on, waiting, undefined, { CLAUDE_JOB_DIR: '/home/pat/.claude/jobs/3f0c12ab' })
    await ui.press({ key: 'ask-agent' })
    await type($, 'Why?')
    expect(toasts.at(-1)).toContain('A chat of this project gets it')
    await $.session.attach({ surface: 'desktop', clientId: 'desktop-2' })
    await ui.press({ key: 'ask-agent' })
    await type($, 'And how?')
    expect(toasts.at(-1)).toContain('This chat gets it')
    await ui.unmount()
  })

  test('an answer is new until its question is opened', async ($, on) => {
    const answered = { ...waiting, waits: 0, isNew: 1, said: [...waiting.said, said('agent', 'One is old.')] }
    const { ui, written } = await listed($, on, answered)
    expect((await ui.find({ key: QUESTION }))?.text).toContain('new · answered')
    await ui.press({ key: QUESTION })
    expect(written('SET seen')).toEqual([])
    await ui.press({ key: QUESTION })
    // As many words as were shown, so that one that comes just now stays new.
    expect(written('SET seen')[0]).toContain('"given":2')
    expect((await ui.find({ key: `${QUESTION}+detail` }))?.text).toContain('One is old.')
    expect(await ui.find({ key: 'urgent' })).toBeUndefined()
    // Beneath the answer it is replied to.
    await ui.press({ key: 'reply-Q-4KD2' })
    await type($, 'and the other?')
    expect(written('SET closed_at = NULL')[0]).toContain('"words":"and the other?"')
    await ui.unmount()
  })

  test('one is written on, marked urgent and closed', async ($, on) => {
    const { toasts, ui, written } = await listed($, on)
    expect(await ui.find({ key: 'reply' })).toBeUndefined()
    await ui.press({ key: QUESTION })
    await ui.press({ key: 'reply' })
    await type($, '! and why?')
    // The mark is for a new one only.
    expect(written('SET closed_at = NULL')[0]).toContain('"words":"! and why?"')
    await ui.press({ key: 'urgent' })
    expect(written('SET is_urgent')[0]).toContain('"given":true')
    expect(toasts.at(-1)).toContain('at once')
    await ui.press({ key: 'close-question' })
    expect(written('SET closed_at = json_extract')).toHaveLength(1)
    await ui.unmount()
  })

  test('a message is held back while it is edited, and let go when it is left', async ($, on) => {
    const { toasts, ui, written } = await listed($, on)
    await ui.press({ key: QUESTION })
    await ui.press({ key: 'edit-message' })
    expect(written('SET held_until = strftime')[0]).toContain('"before":"Why two copies?"')
    expect((await ui.find({ key: 'asking' }))?.props?.value).toBe('Why two copies?')
    await ui.press({ key: 'cancel-asking' })
    expect(written('SET held_until = NULL WHERE held_until')).toHaveLength(1)
    expect(await ui.find({ key: 'asking' })).toBeUndefined()
    // Sent as it was, nothing is changed either.
    await ui.press({ key: 'edit-message' })
    await type($, 'Why two copies? ')
    expect(written('CREATE TEMP TABLE changing')).toEqual([])
    expect(written('SET held_until = NULL WHERE held_until')).toHaveLength(2)
    await ui.press({ key: 'edit-message' })
    await type($, 'Why three?')
    expect(written('CREATE TEMP TABLE changing')[0]).toContain('"words":"Why three?"')
    expect(toasts.at(-1)).toContain('went to an agent')
    // The ledger here changes nothing, as where a chat was first: it is a reply now.
    await type($, 'Why three?')
    expect(written('SET closed_at = NULL')[0]).toContain('"words":"Why three?"')
    await ui.unmount()
  })

  test('its newest message is copied', async ($, on) => {
    const copied: string[] = []
    on('ui.copy', (_$, e) => {
      copied.push(e.text)
      return { value: { isCopied: true } }
    })
    const { toasts, ui } = await listed($, on, { ...waiting, said: [...waiting.said, said('agent', 'One is old.')] })
    expect(await ui.find({ key: 'copy' })).toBeUndefined()
    await ui.press({ key: QUESTION })
    await ui.press({ key: 'copy' })
    expect(copied).toEqual(['One is old.'])
    expect(toasts.at(-1)).toBe('Copied.')
    // Where y says yes to what is asked it does not copy too.
    await ui.press({ key: 'make-bead' })
    expect(await ui.find({ key: 'confirm-bead' })).toBeDefined()
    expect(await ui.find({ key: 'copy' })).toBeUndefined()
    await ui.unmount()
  })

  test('its links are listed beneath it, to be opened and copied', async ($, on) => {
    const copied: string[] = []
    on('ui.copy', (_$, e) => {
      copied.push(e.text)
      return { value: { isCopied: true } }
    })
    const words = 'See [the design](docs/a.md:40), or https://x.test/a.'
    const { calls, toasts, ui } = await listed($, on, { ...waiting, said: [...waiting.said, said('agent', words)] })
    await ui.press({ key: QUESTION })
    await ui.press({ key: QUESTION })
    expect(await ui.find({ type: 'Text', text: /See the design, or/ })).toBeDefined()
    expect((await ui.find({ key: 'link-0' }))?.props?.label).toBe('docs/a.md:40')
    await ui.press({ key: 'link-0' })
    expect(calls.opened).toEqual([expect.objectContaining({ target: 'docs/a.md:40' })])
    expect(toasts.at(-1)).toBe('Opened docs/a.md:40')
    await ui.press({ key: 'copy-link-1' })
    expect(copied).toEqual(['https://x.test/a'])
    await ui.unmount()
  })

  test('what an agent has is not edited', async ($, on) => {
    const { ui } = await listed($, on, { ...waiting, told: 1, isTold: 1 })
    await ui.press({ key: QUESTION })
    expect(await ui.find({ key: 'reply' })).toBeDefined()
    expect(await ui.find({ key: 'edit-message' })).toBeUndefined()
    await ui.unmount()
  })

  test('one becomes a bead after a y, once', async ($, on) => {
    let go: () => void = () => {}
    const made = new Promise<void>(resolve => {
      go = resolve
    })
    const { calls, toasts, ui, written } = await listed($, on, { ...waiting }, async argv => {
      if (argv[1] === 'create') await made
      return argv[1] === 'create' ? 'ws-9\n' : ''
    })
    const created = () => calls.bd.filter(one => one.argv[1] === 'create')
    await ui.press({ key: QUESTION })
    await ui.press({ key: 'make-bead' })
    await ui.press({ key: 'cancel-bead' })
    expect(created()).toEqual([])
    await ui.press({ key: 'make-bead' })
    const first = ui.press({ key: 'confirm-bead' })
    await Promise.resolve()
    await ui.press({ key: 'make-bead' })
    await ui.press({ key: 'confirm-bead' })
    go()
    await first
    expect(created()).toHaveLength(1)
    expect(created()[0]?.cwd).toBe(ROOT)
    expect(created()[0]?.argv).toContain('--type=task')
    expect(written('SET bead')[0]).toContain('"given":"ws-9"')
    expect(toasts.at(-1)).toBe('Q-4KD2 is bead ws-9 now.')
    await ui.unmount()
  })

  test('one stays as it is where bd makes no bead', async ($, on) => {
    const { toasts, ui, written } = await listed($, on, waiting, () => '')
    await ui.press({ key: QUESTION })
    await ui.press({ key: 'make-bead' })
    await ui.press({ key: 'confirm-bead' })
    expect(toasts.at(-1)).toContain('No bead was made of Q-4KD2')
    expect(written('SET bead')).toEqual([])
    // And it can be tried again.
    await ui.press({ key: 'make-bead' })
    expect(await ui.find({ key: 'confirm-bead' })).toBeDefined()
    await ui.unmount()
  })
})

describe('the questions for the agent, given to it', () => {
  /** Where a chat's sign is. */
  const signOf = (id: string): string => `/home/pat/.claude/ledger-pane/chats/${id}.json`
  type Row = { id: string; topic?: string | null; chat?: string; isUrgent?: number; waits?: number; toldTo?: string | null; told?: number; isTold?: number; words?: string; said?: object[]; heldUntil?: number }

  /**
   * A chat with these questions waiting, a clock, and what was submitted of
   * them. `rows` can be changed, which `wrote` then tells. Whether a prompt is to
   * enter a running turn no hook is shown, so no test here sees it. `drop` is
   * why Claude Code takes none, and `keeps` has the ledger fail to put one back.
   */
  const waiting = async ($: Engine, on: On, rows: Row[], drop?: string, env: Record<string, string> = {}, went: object = {}) => {
    const clock = mock.clock(on)
    on('turn.start', (_$, e) => ({ turnId: e.turnId }))
    on('turn.complete', (_$, e) => ({ text: e.answer }))
    on('session.compact', (_$, e) => ({ messages: [...e.messages] }) as never)
    const chat = { id: 's1', wrote: 1, rows, agents: [] as object[], topic: null as string | null, topics: {}, items: [] as object[], refuses: false, keeps: false, isUnread: false, drop, files: { [signOf('s9')]: '{}' } as Record<string, string> }
    on('agent.list', () => ({ value: chat.agents as never }))
    const submitted: string[] = []
    // What came along with messages of others.
    const came: string[] = []
    on('prompt.submit', (_$, e) => {
      const given = (e.context ?? []).filter(text => text.includes('put'))
      if (given.length > 0) {
        if (chat.refuses) return { drop: 'a hook of theirs' }
        came.push(...given)
      }
      if (e.origin?.kind !== 'plugin') return { text: e.text }
      submitted.push(e.text)
      return chat.drop === undefined ? { text: e.text } : { drop: chat.drop }
    })
    on('ui.toast', () => ({ value: undefined }))
    const whole = ({ id, words = `Why ${id}?`, ...more }: Row) => ({
      project: ROOT, id, topic: null, said: [{ who: 'person', words, isAsking: 0, at: '2026-10-25T12:00:00.000Z' }], isUrgent: 0, waits: 1, isNew: 0,
      chat: null, bead: null, planRow: null, toldTo: null, told: 0, isTold: 0, createdAt: '2026-10-25T12:00:00.000Z', closedAt: null, ...more,
    })
    const calls = world(
      on,
      sql => {
        if (sql.startsWith('SELECT DISTINCT chat')) return JSON.stringify(chat.rows.flatMap(one => (one.chat === undefined ? [] : [{ chat: one.chat }])))
        if (sql.includes('AS waiting;')) {
          const isHeld = ({ heldUntil = 0 }: Row): boolean => heldUntil > clock.now()
          const held = chat.rows.filter(isHeld).map(one => new Date(one.heldUntil ?? 0).toISOString())
          return JSON.stringify([{ own_topic: chat.topic, topics: JSON.stringify(chat.topics), held_until: held.sort()[0] ?? null, waiting: JSON.stringify(chat.rows.filter(one => !isHeld(one)).map(whole)) }])
        }
        if (sql.includes('AS questions;')) return JSON.stringify([{ is_on: 0, held: 0, questions: JSON.stringify(chat.rows.map(whole)) }])
        if (sql.startsWith('UPDATE questions SET told =')) {
          const going = chat.rows.filter(one => sql.includes(`"${one.id}"`) && !(one.isTold === 1 && one.toldTo === chat.id))
          for (const one of going) Object.assign(one, { toldTo: chat.id, isTold: 1 })
          chat.wrote += 1
          return JSON.stringify(going.map(({ id }) => ({ id })))
        }
        if (sql.startsWith('UPDATE questions SET told_to = NULL')) {
          if (chat.keeps) return null
          for (const one of chat.rows) if (sql.includes(`"${one.id}"`) && sql.includes(`"sessionId":"${one.toldTo}"`)) one.toldTo = null
          chat.wrote += 1
          return ''
        }
        if (chat.isUnread && isItemsLoad(sql)) return null
        return isItemsLoad(sql) && chat.items.length > 0 ? JSON.stringify(chat.items) : unasked(sql)
      },
      undefined,
      undefined,
      undefined,
      { ...went, env, files: chat.files, stat: name => (name === 'ledger.db' ? { size: 4096, mtimeMs: chat.wrote } : null), id: () => chat.id },
    )
    const sign = (id: string, more: object) => {
      chat.files[signOf(id)] = JSON.stringify({ project: ROOT, at: clock.now(), carries: [], topic: null, used: 1, leads: false, ...more })
    }
    await start($)
    const turn = {
      begins: () => $.turn.start({ turnId: 't' } as never),
      ends: () => $.turn.complete({ turnId: 't', reason: 'answer', answer: '' } as never),
    }
    /** Lets so many seconds go by. */
    const wait = async (seconds: number) => {
      for (let at = 0; at < seconds; at += 2) {
        await clock.advance(LOOK_MS)
        await clock.settle()
      }
    }
    return { calls, came, chat, clock, sign, submitted, turn, wait }
  }

  test('nothing is sent when one is put down, and all in one after two idle minutes, once', async ($, on) => {
    const { chat, submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001' }, { id: 'Q-0002' }])
    // Nobody has used the chat yet.
    await wait(300)
    expect(submitted).toEqual([])
    await turn.begins()
    await wait(300)
    await turn.ends()
    await wait(100)
    expect(submitted).toEqual([])
    await wait(40)
    expect(submitted).toHaveLength(1)
    expect(submitted[0]).toContain('2 questions')
    expect(submitted[0]).toContain('Q-0002: Why Q-0002?')
    await turn.begins()
    await turn.ends()
    await wait(300)
    expect(submitted).toHaveLength(1)
    // Written on, it goes again.
    Object.assign(chat.rows[0] ?? {}, { isTold: 0, words: 'And now?' })
    chat.wrote += 1
    await wait(20)
    expect(submitted).toHaveLength(2)
    expect(submitted[1]).toContain('And now?')
    expect(submitted[1]).not.toContain('Q-0002')
  })

  // It is written to the ID that the chat had, which Claude Code gives anew as it goes on.
  test('one written to a chat follows it to its next ID, though no answer waits for it', async ($, on) => {
    const went = {
      forkedFrom: '{"type":"derived-from","v":1,"sessionId":"s1","sessions":[{"type":"claude_code_session","id":"s0","via":"fork"}]}\n',
      wentOn: () => '{"type":"continued-in","timestamp":"2026-12-22T12:00:00Z","sessionId":"s0","continuedInSessionId":"s1"}\n',
    }
    const rows = [
      { id: 'Q-0001', chat: 's0' },
      { id: 'Q-0002', chat: 'another' },
    ]
    const { submitted, turn, wait } = await waiting($, on, rows, undefined, {}, went)
    await turn.begins()
    await turn.ends()
    await wait(140)
    expect(submitted).toHaveLength(1)
    expect(submitted[0]).toContain('Q-0001')
    expect(submitted[0]).not.toContain('Q-0002')
  })

  test('where the app does not show what woke Claude, it is asked to say so', async ($, on) => {
    const env = { CLAUDE_CODE_ENTRYPOINT: 'sdk-ts', CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS: '1' }
    const { submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001' }], undefined, env)
    await turn.begins()
    await turn.ends()
    await wait(140)
    expect(submitted).toHaveLength(1)
    expect(submitted[0]).toContain('what woke you')
  })

  test('a thread that goes on is given from its new message, and whole after a compaction', async ($, on) => {
    const word = (who: string, words: string, at: string) => ({ who, words, isAsking: 0, at })
    const said = [word('person', 'Why?', '2000-01-01T00:00:00.000Z'), word('agent', 'So.', '2999-01-01T00:00:00.000Z'), word('person', 'And then?', '2999-01-01T00:01:00.000Z')]
    const { chat, clock, submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001', toldTo: 's1', told: 2, said }])
    await turn.begins()
    await turn.ends()
    await wait(140)
    expect(submitted).toHaveLength(1)
    expect(submitted[0]).toContain('gives all of it): And then?')
    expect(submitted[0]).not.toContain('So.')
    await turn.begins()
    await turn.ends()
    // Told before it was compacted, and written on since.
    said[1] = word('agent', 'So.', new Date(clock.now()).toISOString())
    await wait(4)
    await $.session.compact({ trigger: 'manual', messages: [{ role: 'user', text: 'Hello', toolUses: [] }] } as never)
    Object.assign(chat.rows[0] ?? {}, { isTold: 0 })
    chat.wrote += 1
    await wait(140)
    expect(submitted).toHaveLength(2)
    expect(submitted[1]).toContain('Q-0001: Why?\n(You: So.)\nAnd then?')
  })

  test('one that was held back goes once that is over, though nothing is written then', async ($, on) => {
    const { chat, clock, submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001' }])
    Object.assign(chat.rows[0] ?? {}, { heldUntil: clock.now() + 200_000 })
    await turn.begins()
    await turn.ends()
    await wait(180)
    expect(submitted).toEqual([])
    await wait(60)
    expect(submitted).toHaveLength(1)
    expect(submitted[0]).toContain('Why Q-0001?')
  })

  test('an urgent one goes in during a turn, alone', async ($, on) => {
    const { chat, submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001' }])
    await turn.begins()
    await wait(20)
    chat.rows.push({ id: 'Q-0002', isUrgent: 1 })
    chat.wrote += 1
    await wait(4)
    expect(submitted).toHaveLength(1)
    expect(submitted[0]).toContain('as urgent')
    expect(submitted[0]).not.toContain('Q-0001')
    await wait(60)
    expect(submitted).toHaveLength(1)
  })

  test('one waits while the turn begins that Claude was woken for, to send a notification', async ($, on) => {
    on('tool.call', { tool: 'PushNotification' }, () => ({ result: { pushSent: true } }) as never)
    const { chat, submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001' }])
    await turn.begins()
    await turn.ends()
    await wait(40)
    const id = /D-\w+/.exec(String((await callLedger($, { action: 'open', title: 'a' })).result))?.[0] ?? ''
    chat.items = [{ ...ticketRow('', id, { reported_at: null }), kind: 'decision', title: 'a', status: 'open' }]
    await wait(70)
    expect(submitted).toHaveLength(1)
    expect(submitted[0]).toContain('PushNotification')
    await wait(60)
    expect(submitted).toHaveLength(1)
    await turn.begins()
    await turn.ends()
    await wait(140)
    expect(submitted).toHaveLength(2)
    expect(submitted[1]).toContain('Why Q-0001?')
  })

  test('agents at work hold none back', async ($, on) => {
    const { chat, submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001' }])
    // One that has handed in may hang on a command for hours.
    chat.agents = [{ id: 'a1', status: 'waiting' }, { id: 'a2', status: 'running' }]
    await turn.begins()
    await turn.ends()
    await wait(100)
    expect(submitted).toEqual([])
    await wait(40)
    expect(submitted).toHaveLength(1)
  })

  test('it comes with the next message, during a turn too, once', async ($, on) => {
    const { chat, came, submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001', topic: 'T-0001' }, { id: 'Q-0002', topic: 'T-0002' }])
    Object.assign(chat, { topic: 'T-0001', topics: { 'T-0001': 'export' } })
    await turn.begins()
    await wait(20)
    await $.prompt.submit({ text: 'Go on.' } as never)
    expect(came).toHaveLength(1)
    expect(came[0]).toContain('Q-0001 (topic export): Why Q-0001?')
    expect(came[0]).not.toContain('Q-0002')
    expect(chat.rows.map(one => one.toldTo ?? null)).toEqual(['s1', null])
    await $.prompt.submit({ text: 'And on.' } as never)
    await turn.ends()
    await wait(300)
    expect(came).toHaveLength(1)
    expect(submitted).toEqual([])
  })

  test('the first message of a chat brings it, unless one that coordinates is open', async ($, on) => {
    const { came, chat, sign } = await waiting($, on, [{ id: 'Q-0001' }])
    sign('s9', { leads: true })
    await $.prompt.submit({ text: 'Hello.' } as never)
    expect(came).toEqual([])
    delete chat.files[signOf('s9')]
    await $.prompt.submit({ text: 'Hello again.' } as never)
    expect(came).toHaveLength(1)
  })

  test('looked up by a chat it is not for, it still waits for the other', async ($, on) => {
    const rows = [{ id: 'Q-0001' }]
    const { calls, chat, sign } = await waiting($, on, rows)
    sign('s9', { leads: true })
    expect((await callQuery($, { id: 'Q-0001' })).result).toContain('not for you')
    expect(calls.sql.some(sql => sql.startsWith('UPDATE questions SET told ='))).toBe(false)
    delete chat.files[signOf('s9')]
    expect((await callQuery($, { id: 'Q-0001' })).result).toContain('It waits for you')
    expect(calls.sql.some(sql => sql.startsWith('UPDATE questions SET told ='))).toBe(true)
  })

  test('it does not come with a slash command', async ($, on) => {
    const { came, chat } = await waiting($, on, [{ id: 'Q-0001' }])
    await $.prompt.submit({ text: '/review', command: { name: 'review', args: '' } } as never)
    expect(came).toEqual([])
    expect(chat.rows[0]?.toldTo ?? null).toBeNull()
  })

  test('where the message is not taken, it still waits', async ($, on) => {
    const { came, chat } = await waiting($, on, [{ id: 'Q-0001' }])
    chat.refuses = true
    await $.prompt.submit({ text: 'Go on.' } as never)
    expect(chat.rows[0]?.toldTo).toBeNull()
    chat.refuses = false
    await $.prompt.submit({ text: 'Go on.' } as never)
    expect(came).toHaveLength(1)
    expect(chat.rows[0]?.toldTo).toBe('s1')
  })

  test('of two chats one gets it: the one that coordinates, until it closes', async ($, on) => {
    const { chat, sign, submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001' }, { id: 'Q-0002', toldTo: 's9', isTold: 1 }])
    await turn.begins()
    await turn.ends()
    for (let at = 0; at < 4; at += 1) {
      sign('s9', { leads: true })
      await wait(50)
    }
    expect(submitted).toEqual([])
    // Its sign is not renewed any more.
    await wait(120)
    expect(submitted).toHaveLength(1)
    expect(submitted[0]).toContain('2 questions')
    expect(chat.rows.map(one => one.toldTo)).toEqual(['s1', 's1'])
  })

  test('after a compaction what still waits is given again, once', async ($, on) => {
    const { submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001', toldTo: 's1', isTold: 1 }])
    await turn.begins()
    await turn.ends()
    await wait(200)
    expect(submitted).toEqual([])
    await $.session.compact({ trigger: 'manual', messages: [{ role: 'user', text: 'Hello', toolUses: [] }] } as never)
    await wait(140)
    expect(submitted).toHaveLength(1)
    await turn.begins()
    await turn.ends()
    await wait(300)
    expect(submitted).toHaveLength(1)
  })

  test('after a /clear the next chat is given it, once it is used', async ($, on) => {
    const { chat, submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001', toldTo: 's1', isTold: 1 }])
    await turn.begins()
    await turn.ends()
    await $.session.end({ reason: 'clear', sessionId: 's1' } as never)
    chat.id = 's2'
    await wait(200)
    expect(submitted).toEqual([])
    await turn.begins()
    await turn.ends()
    await wait(140)
    expect(submitted).toHaveLength(1)
    expect(chat.rows[0]?.toldTo).toBe('s2')
  })

  test('one that was not taken goes after the next turn', async ($, on) => {
    const { chat, submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001', isUrgent: 1 }], 'a Stop stands')
    await turn.begins()
    await wait(60)
    expect(submitted).toHaveLength(1)
    chat.drop = undefined
    await turn.ends()
    await wait(20)
    expect(submitted).toHaveLength(2)
    expect(submitted[1]).toContain('Q-0001')
  })

  test('one that was not taken is given to the chat when it is resumed', async ($, on) => {
    const { chat, submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001', isUrgent: 1 }], 'a Stop stands')
    await turn.begins()
    await wait(20)
    expect(submitted).toHaveLength(1)
    expect(chat.rows[0]?.toldTo).toBe(null)
    await $.session.end({ reason: 'other', sessionId: 's1' } as never)
    chat.drop = undefined
    await start($)
    await turn.begins()
    await turn.ends()
    await wait(140)
    expect(submitted).toHaveLength(2)
  })

  describe('in the background', () => {
    const env = { CLAUDE_JOB_DIR: '/home/pat/.claude/jobs/3f0c12ab' }
    /** The chat's own last sign, among the files written. */
    const last = (signs: [string, string][]): object => JSON.parse(signs.filter(([path]) => path === signOf('s1')).at(-1)?.[1] ?? '{}')
    /** What `claude --bg` begins it with, which Claude Code says was typed. */
    const begin = ($: Engine) => $.prompt.submit({ text: 'Build it.', origin: { kind: 'composer' } } as never)
    /** The person types a letter in the prompt box. */
    const type = ($: Engine) => $.prompt.edit({ origin: { kind: 'composer' }, text: '', cursor: 0, start: 0, end: 0, inputText: 'a' } as never)

    test('a chat that nobody has come to is given nothing, and says so', async ($, on) => {
      const signs: [string, string][] = []
      const { came, chat, submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001' }, { id: 'Q-0002', isUrgent: 1 }], undefined, env, { signs })
      await begin($)
      await turn.begins()
      await wait(20)
      await turn.ends()
      await wait(300)
      await $.prompt.submit({ text: 'It landed.', origin: { kind: 'task-notification' } } as never)
      expect([submitted, came]).toEqual([[], []])
      expect(last(signs)).toMatchObject({ used: null, attended: false })
      expect((await callQuery($, { id: 'Q-0001' })).result).toContain('a chat that the person uses, not for you')
      expect(chat.rows.map(one => one.toldTo ?? null)).toEqual([null, null])
    })

    test('in a list it is not told that one is its own, until the person has come', async ($, on) => {
      on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
      await waiting($, on, [{ id: 'Q-0001' }], undefined, env)
      const lists = async () => [String((await callQuery($, {})).result), String((await callQuery($, { kind: 'question' })).result)]
      const [all, alone] = await lists()
      expect(all).not.toMatch(/Q-0001|for you/)
      expect(alone).toContain('for a chat that the person uses, not for you')
      expect(alone).toContain('Q-0001')
      await type($)
      const [allThen, aloneThen] = await lists()
      expect(allThen).toContain('to answer with answer_question')
      expect(aloneThen).toContain('1 of them waiting for you')
    })

    test('it is given what waits once the person types there', async ($, on) => {
      on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
      const signs: [string, string][] = []
      const { submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001' }], undefined, env, { signs })
      await begin($)
      await turn.begins()
      await turn.ends()
      await wait(140)
      expect(submitted).toEqual([])
      expect(await type($)).toMatchObject({ text: 'a' })
      await wait(4)
      expect(submitted).toHaveLength(1)
      expect(last(signs)).toMatchObject({ used: expect.any(Number), attended: true })
    })

    test('it is given it with a message from the phone', async ($, on) => {
      const { came } = await waiting($, on, [{ id: 'Q-0001' }], undefined, env)
      await $.prompt.submit({ text: 'And now?', origin: { kind: 'bridge' } } as never)
      expect(came).toHaveLength(1)
    })

    test('it is given it once an app has attached', async ($, on) => {
      const { came } = await waiting($, on, [{ id: 'Q-0001' }], undefined, env)
      await begin($)
      expect(came).toEqual([])
      await $.session.attach({ surface: 'desktop', clientId: 'desktop-2' })
      await begin($)
      expect(came).toHaveLength(1)
    })

    test('a message from Slack makes it the person’s too', async ($, on) => {
      const { came } = await waiting($, on, [{ id: 'Q-0001' }], undefined, env)
      await $.prompt.submit({ text: 'And now?', origin: { kind: 'slack-ping' } } as never)
      expect(came).toHaveLength(1)
    })

    test('loaded again before the person comes, it still knows of its turns and what it was told', async ($, on) => {
      on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
      const signs: [string, string][] = []
      const { chat, submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001' }], undefined, env, { signs })
      await $.turn.start({ turnId: 'a', agentId: 'a1' } as never)
      await turn.begins()
      await turn.ends()
      await wait(140)
      const before = last(signs) as Record<string, unknown>
      expect(before).toMatchObject({ used: null, lastTurn: expect.any(Number), leads: true, attended: false })
      chat.files[signOf('s1')] = JSON.stringify(before)
      await start($)
      await wait(300)
      expect(submitted).toEqual([])
      await type($)
      await wait(140)
      expect(submitted).toHaveLength(1)
      expect(last(signs)).toMatchObject({ used: before.lastTurn, leads: true, since: before.since, attended: true })
    })

    test('loaded again, it goes on as the person’s', async ($, on) => {
      const { sign, submitted, wait } = await waiting($, on, [{ id: 'Q-0001' }], undefined, env)
      sign('s1', { used: 1, attended: true, process: PROCESS })
      await start($)
      await wait(140)
      expect(submitted).toHaveLength(1)
    })

    test('loaded again before its first turn, it is still the person’s', async ($, on) => {
      const { came, sign } = await waiting($, on, [{ id: 'Q-0001' }], undefined, env)
      sign('s1', { used: null, attended: true, process: PROCESS })
      await start($)
      await begin($)
      expect(came).toHaveLength(1)
    })

    test('loaded again, it knows by the sign it gave itself that the person came', async ($, on) => {
      on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
      const signs: [string, string][] = []
      const { came, chat, clock, wait } = await waiting($, on, [{ id: 'Q-0001' }], undefined, env, { signs })
      await wait(4)
      await type($)
      await clock.settle()
      chat.files[signOf('s1')] = JSON.stringify(last(signs))
      await start($)
      await begin($)
      expect(came).toHaveLength(1)
    })

    test('started anew under its ID, it knows its turns from the old sign, and not that the person came', async ($, on) => {
      const signs: [string, string][] = []
      const { came, sign, wait } = await waiting($, on, [{ id: 'Q-0001' }], undefined, env, { signs })
      const since = '2026-10-25T12:00:00.000Z'
      sign('s1', { used: 1, lastTurn: 1, leads: true, since, attended: true, process: '4710' })
      await start($)
      await begin($)
      await wait(4)
      expect(came).toEqual([])
      expect(last(signs)).toMatchObject({ used: null, lastTurn: 1, leads: true, since, attended: false, process: PROCESS })
    })

    test('an app that was there before the plugin was loaded again shows the person', async ($, on) => {
      const { sign, submitted, wait } = await waiting($, on, [{ id: 'Q-0001' }], undefined, env, { surfaces: ['terminal', 'desktop'] })
      sign('s1', { used: 1 })
      await start($)
      await wait(140)
      expect(submitted).toHaveLength(1)
    })

    test('a terminal alone does not show the person', async ($, on) => {
      const { came } = await waiting($, on, [{ id: 'Q-0001' }], undefined, env, { surfaces: ['terminal'] })
      await begin($)
      expect(came).toEqual([])
    })

    for (const reason of ['clear', 'resume']) {
      test(`after a ${reason} it is the person's still, and a worker is one still`, async ($, on) => {
        on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
        const { came, chat } = await waiting($, on, [{ id: 'Q-0001' }], undefined, env)
        const goesOn = async (id: string) => {
          await $.session.end({ reason, sessionId: chat.id } as never)
          chat.id = id
          chat.wrote += 1
        }
        await goesOn('s2')
        await begin($)
        expect(came).toEqual([])
        await type($)
        await goesOn('s3')
        await begin($)
        expect(came).toHaveLength(1)
      })
    }

    /** Claude answers a question. */
    const answer = ($: Engine, id: string) => $.tool.call({ tool: 'mcp__ledger-pane__answer_question', id, answer: 'One is old.' } as unknown as Parameters<Engine['tool']['call']>[0])

    test('one whose answer was refused is given again once the person comes, and another chat’s is left', async ($, on) => {
      on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
      const rows = [
        { id: 'Q-0001', toldTo: 's1', isTold: 1 },
        { id: 'Q-0002', toldTo: 's9', isTold: 1 },
        { id: 'Q-0003', toldTo: 's1', isTold: 1, waits: 0 },
      ]
      const { calls, chat, sign, submitted, turn, wait } = await waiting($, on, rows, undefined, env)
      for (const { id } of rows) expect((await answer($, id)).deny).toContain('they have not come to this one')
      expect(chat.rows.map(one => one.toldTo)).toEqual([null, 's9', 's1'])
      expect(calls.sql.filter(sql => sql.startsWith('UPDATE questions SET told_to = NULL'))).toHaveLength(1)
      sign('s9', { used: 0 })
      await turn.begins()
      await turn.ends()
      await type($)
      await wait(50)
      sign('s9', { used: 0 })
      await wait(50)
      sign('s9', { used: 0 })
      await wait(40)
      expect(submitted).toHaveLength(1)
      expect(submitted[0]).toContain('Q-0001')
      expect(submitted[0]).not.toMatch(/Q-0002|Q-0003/)
    })

    test('one whose answer was refused is refused also where it cannot be put back, and is given again', async ($, on) => {
      on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
      const { chat, submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001', toldTo: 's1', isTold: 1 }], undefined, env)
      chat.keeps = true
      expect((await answer($, 'Q-0001')).deny).toContain('they have not come to this one')
      expect(chat.rows[0]?.toldTo).toBe('s1')
      await turn.begins()
      await turn.ends()
      await type($)
      await wait(140)
      expect(submitted).toHaveLength(1)
    })

    test('one told to the chat under its earlier ID is given again too once its answer was refused', async ($, on) => {
      on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
      const went = {
        forkedFrom: '{"type":"derived-from","v":1,"sessionId":"s1","sessions":[{"type":"claude_code_session","id":"s0","via":"fork"}]}\n',
        wentOn: () => '{"type":"continued-in","timestamp":"2026-12-22T12:00:00Z","sessionId":"s0","continuedInSessionId":"s1"}\n',
      }
      // The last has the plugin look up which chats went on as this one.
      const rows = [{ id: 'Q-0001', toldTo: 's0', isTold: 1 }, { id: 'Q-0002', toldTo: 's9', isTold: 1 }, { id: 'Q-0003', chat: 'another' }]
      const { chat, submitted, turn, wait } = await waiting($, on, rows, undefined, env, went)
      for (const id of ['Q-0001', 'Q-0002']) expect((await answer($, id)).deny).toContain('they have not come to this one')
      expect(chat.rows.map(one => one.toldTo ?? null)).toEqual([null, 's9', null])
      await turn.begins()
      await turn.ends()
      await type($)
      await wait(140)
      expect(submitted).toHaveLength(1)
      expect(submitted[0]).toContain('Q-0001')
    })

    test('one whose answer was refused while the ledger could not be read is given again, and another chat’s is left', async ($, on) => {
      on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
      const rows = [{ id: 'Q-0001', toldTo: 's1', isTold: 1 }, { id: 'Q-0002', toldTo: 's9', isTold: 1 }]
      const { calls, chat, sign, submitted, turn, wait } = await waiting($, on, rows, undefined, env)
      // Linked, so that the one read which fails is that of the questions.
      await begin($)
      chat.isUnread = true
      for (const { id } of rows) expect((await answer($, id)).deny).toContain('they have not come to this one')
      chat.isUnread = false
      expect(calls.sql.some(sql => sql.startsWith('UPDATE questions SET told_to = NULL'))).toBe(false)
      await turn.begins()
      await turn.ends()
      await type($)
      for (let at = 0; at < 3; at += 1) {
        sign('s9', { used: 0 })
        await wait(48)
      }
      expect(submitted).toHaveLength(1)
      expect(submitted[0]).toContain('Q-0001')
      expect(submitted[0]).not.toContain('Q-0002')
    })

    test('a key pressed as the plugin begins to load counts, before anything else is known', async ($, on) => {
      on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
      const signs: [string, string][] = []
      let go = (): void => undefined
      let held: Promise<void> | null = null
      // The first that a start waits for is whether the ledger is turned off.
      const touching = async (path: string, doing: string): Promise<void> => {
        if (path.endsWith('/ledger-pane/off') && doing === 'exists') await held
      }
      const { clock, wait } = await waiting($, on, [], undefined, env, { signs, touching })
      held = new Promise(done => (go = done))
      const started = start($)
      await clock.settle()
      await type($)
      go()
      await started
      // The sign as of the next look: the key itself had one written already.
      await wait(4)
      expect(last(signs)).toMatchObject({ attended: true })
    })

    test('a key pressed while the plugin is loaded again does not undo what the old sign says', async ($, on) => {
      on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
      const signs: [string, string][] = []
      let go = (): void => undefined
      let held: Promise<void> | null = null
      const touching = async (path: string, doing: string): Promise<void> => {
        if (path === signOf('s1') && doing === 'exists') await held
      }
      const { clock, sign, submitted, wait } = await waiting($, on, [{ id: 'Q-0001' }], undefined, env, { signs, touching })
      await wait(4)
      sign('s1', { used: null, lastTurn: 1, leads: true, since: '2026-10-25T12:00:00.000Z', attended: false })
      held = new Promise(done => (go = done))
      const count = signs.length
      const started = start($)
      await clock.settle()
      await type($)
      await clock.settle()
      expect(signs).toHaveLength(count)
      go()
      await started
      await clock.settle()
      // At once, and not at the next look.
      expect(signs).toHaveLength(count + 1)
      expect(last(signs)).toMatchObject({ used: 1, lastTurn: 1, leads: true, since: '2026-10-25T12:00:00.000Z', attended: true })
      await wait(140)
      expect(submitted).toHaveLength(1)
    })

    test('a message from the phone while the plugin is loaded again makes it the person’s', async ($, on) => {
      const signs: [string, string][] = []
      let go = (): void => undefined
      let held: Promise<void> | null = null
      const touching = async (path: string, doing: string): Promise<void> => {
        if (path === signOf('s1') && doing === 'exists') await held
      }
      const { clock } = await waiting($, on, [], undefined, env, { signs, touching })
      held = new Promise(done => (go = done))
      const started = start($)
      await clock.settle()
      await $.prompt.submit({ text: 'And now?', origin: { kind: 'bridge' } } as never)
      go()
      await started
      await clock.settle()
      expect(last(signs)).toMatchObject({ attended: true })
    })

    /** Claude puts a question in a dialog, and this comes of it. */
    const dialogs: [string, object, boolean][] = [
      ['answered', { result: { questions: [], answers: { 'Which?': 'A' } } }, true],
      ['answered with words of their own', { result: { questions: [], answers: {}, response: 'Neither: do C' } }, true],
      ['answered by asking for other questions', { result: { questions: [], answers: {}, followUp: true } }, true],
      ['answered with a note alone', { result: { questions: [], answers: {}, annotations: { 'Which?': { notes: 'Neither: do C' } } } }, true],
      ['whose words ran out of time', { result: { questions: [], answers: {}, response: 'A', annotations: { 'Which?': { notes: 'A' } }, followUp: true, afkTimeoutMs: 60_000 } }, false],
      ['left with an empty note', { result: { questions: [], answers: {}, annotations: { 'Which?': { notes: ' ' } } } }, false],
      ['left with empty words', { result: { questions: [], answers: {}, response: ' ', followUp: false } }, false],
      ['that ran out of time', { result: { questions: [], answers: { 'Which?': 'A' }, afkTimeoutMs: 60_000 } }, false],
      ['left without an answer', { result: { questions: [], answers: {} } }, false],
      ['answered with nothing', { result: { questions: [], answers: { 'Which?': ' ' } } }, false],
      ['that was refused', { deny: 'nobody is there' }, false],
    ]
    for (const [how, outcome, isCome] of dialogs) {
      test(`a dialog ${how} ${isCome ? 'shows' : 'does not show'} the person`, async ($, on) => {
        on('tool.call', { tool: 'AskUserQuestion' }, () => outcome as never)
        const signs: [string, string][] = []
        const { clock, wait } = await waiting($, on, [], undefined, env, { signs })
        await wait(4)
        await $.tool.call({ tool: 'AskUserQuestion', questions: [{ question: 'Which?', header: 'Which', multiSelect: false, options: [{ label: 'A', description: '' }, { label: 'B', description: '' }] }] })
        await clock.settle()
        expect(last(signs)).toMatchObject({ attended: isCome })
      })
    }

    test('a dialog that Claude answered itself does not show the person', async ($, on) => {
      on('tool.call', { tool: 'AskUserQuestion' }, (_$, e) => ({ result: { questions: [], answers: e.answers ?? {} } }))
      const signs: [string, string][] = []
      const { clock, wait } = await waiting($, on, [], undefined, env, { signs })
      await wait(4)
      await $.tool.call({
        tool: 'AskUserQuestion',
        questions: [{ question: 'Which?', header: 'Which', multiSelect: false, options: [{ label: 'A', description: '' }, { label: 'B', description: '' }] }],
        answers: { 'Which?': 'A' },
      })
      await clock.settle()
      expect(last(signs)).toMatchObject({ attended: false })
    })

    for (const reason of ['clear', 'resume']) {
      test(`after a ${reason} the new chat's sign says at the first key that the person is there`, async ($, on) => {
        on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
        const signs: [string, string][] = []
        const { chat, clock, wait } = await waiting($, on, [], undefined, env, { signs })
        const ofNew = () => signs.filter(([path]) => path === signOf('s2'))
        await type($)
        await wait(4)
        await $.session.end({ reason, sessionId: 's1' } as never)
        const count = signs.length
        // The ID is still the old one's, whose sign is not written again.
        await type($)
        await clock.settle()
        expect(signs).toHaveLength(count)
        chat.id = 's2'
        await type($)
        await clock.settle()
        expect(ofNew()).toHaveLength(1)
        expect(JSON.parse(ofNew()[0]?.[1] ?? '{}')).toMatchObject({ attended: true })
        await type($)
        await clock.settle()
        expect(ofNew()).toHaveLength(1)
      })
    }

    /** Each way in which the person comes, but for the pane's. */
    const ways: [string, ($: Engine) => Promise<unknown>][] = [
      ['types', type],
      ['writes from the phone', $ => $.prompt.submit({ text: 'And now?', origin: { kind: 'bridge' } } as never)],
      ['attaches an app', $ => $.session.attach({ surface: 'desktop', clientId: 'desktop-2' })],
    ]
    for (const [way, come] of ways) {
      test(`its sign says so at once when the person ${way}`, async ($, on) => {
        on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
        const signs: [string, string][] = []
        const { clock, wait } = await waiting($, on, [], undefined, env, { signs })
        await wait(4)
        expect(last(signs)).toMatchObject({ attended: false })
        const count = signs.length
        await come($)
        await clock.settle()
        expect(last(signs)).toMatchObject({ attended: true })
        await type($)
        await clock.settle()
        expect(signs).toHaveLength(count + 1)
      })
    }

    test('a sign that is being written does not undo the one that says so', async ($, on) => {
      on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
      const signs: [string, string][] = []
      let go = (): void => undefined
      let held: Promise<void> | null = new Promise(done => (go = done))
      // The first to be written takes long.
      const touching = async (path: string, doing: string): Promise<void> => {
        if (doing !== 'write' || path !== signOf('s1') || held === null) return
        const first = held
        held = null
        await first
      }
      const { clock, wait } = await waiting($, on, [], undefined, env, { signs, touching })
      await wait(4)
      await type($)
      await clock.settle()
      go()
      await clock.settle()
      expect(last(signs)).toMatchObject({ attended: true })
    })

    test('a sign that cannot be written keeps no key from the prompt box', async ($, on) => {
      on('prompt.edit', (_$, e) => ({ text: e.text + e.inputText, cursor: 1 }))
      const signs: [string, string][] = []
      const logged: string[] = []
      let isFull = false
      const touching = (path: string): Promise<void> => (isFull && path === signOf('s1') ? Promise.reject(new Error('disk full')) : Promise.resolve())
      const { clock, wait } = await waiting($, on, [], undefined, env, { signs, touching, logged })
      await wait(4)
      isFull = true
      expect(await type($)).toMatchObject({ text: 'a' })
      await clock.settle()
      expect(last(signs)).toMatchObject({ attended: false })
      expect(logged.filter(text => text.includes('saying that the person came'))).toHaveLength(1)
      isFull = false
      await wait(4)
      expect(last(signs)).toMatchObject({ attended: true })
    })

    test('a sign of an older plugin does not make it the person’s', async ($, on) => {
      const { sign, submitted, wait } = await waiting($, on, [{ id: 'Q-0001' }], undefined, env)
      sign('s1', { used: 1 })
      await start($)
      await wait(300)
      expect(submitted).toEqual([])
    })
  })

  test('a chat in the background keeps none from this one', async ($, on) => {
    const { chat, sign, submitted, turn, wait } = await waiting($, on, [{ id: 'Q-0001' }, { id: 'Q-0002', toldTo: 's9', isTold: 1 }])
    await turn.begins()
    await turn.ends()
    for (let at = 0; at < 3; at += 1) {
      sign('s9', { leads: true, used: null, attended: false })
      await wait(50)
    }
    expect(submitted).toHaveLength(1)
    expect(submitted[0]).toContain('2 questions')
    expect(chat.rows.map(one => one.toldTo)).toEqual(['s1', 's1'])
  })

  test('loaded again, the plugin goes on from the sign it gave', async ($, on) => {
    const { sign, submitted, wait } = await waiting($, on, [{ id: 'Q-0001' }])
    await wait(4)
    sign('s1', { used: 1 })
    await start($)
    await wait(140)
    expect(submitted).toHaveLength(1)
  })
})
