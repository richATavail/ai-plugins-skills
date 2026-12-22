import { describe, expect, test } from 'claude-code/testing'

import type { TicketItem } from '../types'
import type { StatusCommand } from './trackers.ts'
import { commandFor, parseTrackers, plainLine, plainText, readContent, readStatus, ticketsToCheck } from './trackers.ts'

/** The entry the documentation gives as its example, which must work as printed. */
const GITLAB = {
  links: ['https://gitlab.com/'],
  status: { run: ['glab', 'issue', 'view', '{url}', '--output', 'json'], title: 'title', state: 'state', closed: ['closed'] },
  content: ['glab', 'issue', 'view', '{url}'],
}

/** The settings a file holding `entries` gives. */
const parsed = (entries: unknown) => parseTrackers(JSON.stringify(entries))

/** The one problem `gitlab` has when its entry is changed by `overrides`, beside a sound entry that must be kept. */
const problemOf = (overrides: Readonly<Record<string, unknown>>): string | undefined => {
  const settings = parsed({ gitlab: { ...GITLAB, ...overrides }, other: { content: ['trk', '{id}'] } })
  expect([...settings.trackers.keys()]).toEqual(['other'])
  expect(settings.problems).toHaveLength(1)
  return settings.problems[0]
}

describe('reading the settings', () => {
  test('the documented entry is read with no problems', () => {
    const settings = parsed({ gitlab: GITLAB })
    expect(settings.problems).toEqual([])
    expect(settings.trackers.get('gitlab')).toEqual(GITLAB)
  })

  // Tickets are recorded under lowercase names, so an entry must be found
  // by one; and both commands are optional.
  test('a name is lowercased, and what is left out is absent', () => {
    expect(parsed({ GitLab: { content: ['trk', '{id}'] } }).trackers.get('gitlab')).toEqual({ links: [], status: null, content: ['trk', '{id}'] })
    const untitled = parsed({ jira: { status: { run: ['trk'], state: 's', closed: [] } } })
    expect(untitled.trackers.get('jira')?.status?.title).toBe(null)
    expect(parsed({ jira: { content: ['a'] }, Jira: { content: ['b'] } })).toEqual({
      trackers: new Map([['jira', { links: [], status: null, content: ['a'] }]]),
      problems: ['jira: named more than once'],
    })
  })

  // The person edits this file by hand: a slip in one entry must cost that
  // entry alone, and say what to fix.
  test('a bad entry is left out with what is wrong, and the others kept', () => {
    const { status } = GITLAB
    expect(problemOf({ status: { ...status, run: [] } })).toBe('gitlab: status.run must be a list of text')
    expect(problemOf({ status: { ...status, run: 'glab issue view' } })).toBe('gitlab: status.run must be a list of text')
    expect(problemOf({ status: { ...status, run: ['glab', 5] } })).toBe('gitlab: status.run must be a list of text')
    expect(problemOf({ content: [] })).toBe('gitlab: content must be a list of text')
    expect(problemOf({ content: ['', '{id}'] })).toBe('gitlab: content must be a list of text')
    expect(problemOf({ links: undefined })).toBe('gitlab: links is needed, since a command uses {url}')
    expect(problemOf({ links: [] })).toBe('gitlab: links is needed, since a command uses {url}')
    expect(problemOf({ status: { ...status, state: undefined } })).toBe('gitlab: status needs state and closed')
    expect(problemOf({ status: { ...status, closed: undefined } })).toBe('gitlab: status needs state and closed')
    expect(problemOf({ status: { ...status, closed: 'closed' } })).toBe('gitlab: status needs state and closed')
    expect(problemOf({ status: { ...status, title: 5 } })).toBe('gitlab: status.title must be text')
    expect(problemOf({ status: 'glab' })).toBe('gitlab: status must be an object')
  })

  // A link that begins another way would let a command reach a host the
  // person did not name.
  test('links that are no https addresses are refused', () => {
    for (const links of [['http://gitlab.com/'], ['gitlab.com'], ['https://a@gitlab.com/'], ['https://'], 'https://gitlab.com/', [5], {}]) {
      expect(problemOf({ links })).toBe('gitlab: links must be https addresses')
    }
  })

  // A mistyped key is otherwise ignored in silence, and the person is left
  // to wonder why nothing is shown. What they did get right still works.
  test('a key that is not known is named, and the rest of the entry works', () => {
    const { content, ...rest } = GITLAB
    const settings = parsed({ gitlab: { ...rest, contnet: content, status: { ...GITLAB.status, tilte: 'title' } } })
    expect(settings.problems).toEqual(['gitlab: unknown keys "contnet", "status.tilte"'])
    expect(settings.trackers.get('gitlab')?.status?.run).toEqual(GITLAB.status.run)
    expect(settings.trackers.get('gitlab')?.content).toBe(null)
    expect(parsed({ gitlab: { ...GITLAB, Links: [] } }).problems).toEqual(['gitlab: unknown key "Links"'])
    expect(parsed({ gitlab: GITLAB }).problems).toEqual([])
  })

  // Such a key reads as a right one, which is what makes it hard to find.
  test('a key that only looks right says what is wrong with it', () => {
    for (const key of ['content ', 'con\u200btent']) {
      expect(parsed({ gitlab: { ...GITLAB, [key]: ['trk'] } }).problems[0]).toMatch(/\(with hidden characters or spaces\)$/)
    }
    expect(parsed({ gitlab: { ...GITLAB, 'a", "b': 1 } }).problems).toEqual(['gitlab: unknown key "a\\", \\"b"'])
  })

  test('an entry refused as a repeat is not looked into', () => {
    const { problems } = parsed({ Jira: { content: ['trk'], x: 1 }, jira: { content: ['trk'], x: 1 } })
    expect(problems).toEqual(['jira: unknown key "x"', 'jira: named more than once'])
  })

  // The mistyped key is often why the entry does not hold up.
  test('an unknown key is named beside what it leaves missing', () => {
    const { state, ...status } = GITLAB.status
    expect(parsed({ gitlab: { ...GITLAB, status: { ...status, stat: state } } }).problems).toEqual([
      'gitlab: status needs state and closed',
      'gitlab: unknown key "status.stat"',
    ])
  })

  // The pane draws what the file holds, so it is drawn as text and not at length.
  test('unknown keys are shown plain and cut short', () => {
    const [problem = ''] = parsed({ gitlab: { ...GITLAB, ['\u001b[31mred\nx']: 1, ['k'.repeat(5000)]: 1 } }).problems
    expect(problem).toMatch(/^gitlab: unknown keys "red x" \(with hidden characters or spaces\), "k+…"$/)
    expect(problem.length).toBeLessThan(140)
    const many = parsed({ gitlab: { ...GITLAB, ...Object.fromEntries(Array.from({ length: 9 }, (_, at) => [`k${at}`, 1])) } })
    expect(many.problems).toEqual(['gitlab: unknown keys "k0", "k1", "k2", "k3", "k4" and 4 more'])
  })

  // Otherwise whoever names a ticket would name the program that runs.
  test('the program cannot be a placeholder', () => {
    for (const program of ['{id}', '{url}', './{id}']) {
      expect(problemOf({ content: [program] })).toBe('gitlab: the program cannot be a placeholder')
      expect(problemOf({ status: { ...GITLAB.status, run: [program] } })).toBe('gitlab: the program cannot be a placeholder')
    }
  })

  // A shell reads its command text as code: an ID or link put there is
  // whatever Claude was given, and would run.
  test('a placeholder cannot be inside a shell’s command text', () => {
    const problem = "gitlab: a placeholder cannot be inside a shell's command text; pass it as an argument"
    const refused = [
      ['sh', '-c', 'tool view {id} | jq .'],
      ['sh', '-c', 'tool view "{url}"'],
      ['/bin/bash', '-lc', '{id}'],
      ['env', 'A=1', 'sh', '-c', '{id}'],
      ['zsh', '-f', '-c', '{id}'],
      ['bash', '-o', 'pipefail', '-ec', '{id}'],
      ['dash', '-c', '-e', '{id}'],
      ['bash', '-c', '-o', 'pipefail', '--', '{id}'],
      ['bash', '-co', 'pipefail', '{id}'],
      ['ksh', '-c', '{id}'],
      ['fish', '-c{id}'],
      ['fish', '--command', '{id}'],
      ['fish', '--command={id}'],
      ['fish', '--init-command', '{id}'],
    ]
    for (const argv of refused) {
      expect(problemOf({ content: argv })).toBe(problem)
      expect(problemOf({ status: { ...GITLAB.status, run: argv } })).toBe(problem)
    }
  })

  // The way to use a pipe all the same: after the command text, arguments
  // reach the shell as text, whatever they hold.
  test('a placeholder may be an argument of a shell’s command', () => {
    const run = ['sh', '-c', "tool view \"$1\" | jq '{state: .fields.status.name}'", 'sh', '{url}']
    const settings = parsed({ jira: { links: ['https://x.test/'], status: { run, state: 'state', closed: ['Done'] }, content: ['tool', '-c', '{id}'] } })
    expect(settings.problems).toEqual([])
    const id = 'X;touch${IFS}f$(id)'
    expect(commandFor([...run.slice(0, 4), '{id}'], { id, url: null }, [])).toEqual({ argv: [...run.slice(0, 4), id] })
    expect(parsed({ jira: { content: ['sh', 'show.sh', '{id}'] } }).problems).toEqual([])
  })

  test('bd cannot be redefined, in any case', () => {
    for (const name of ['bd', 'BD']) {
      expect(parsed({ [name]: { content: ['x'] } })).toEqual({ trackers: new Map(), problems: ['bd: built in, and cannot be redefined'] })
    }
  })

  // Whatever the file holds, beads and decisions must go on working.
  test('a file of another shape is a problem, never a failure', () => {
    for (const text of ['', '{', 'nope']) {
      expect(parseTrackers(text)).toEqual({ trackers: new Map(), problems: ['the tracker settings are not valid JSON'] })
    }
    for (const text of ['[]', 'null', '5', '"x"']) {
      expect(parseTrackers(text)).toEqual({ trackers: new Map(), problems: ['the tracker settings must be an object naming each tracker'] })
    }
    for (const entry of [null, 5, 'x', []]) expect(parsed({ jira: entry }).problems).toEqual(['jira: must be an object'])
    expect(parsed({}).problems).toEqual([])
  })

  // Names every object inherits must be plain names here, defined or not.
  test('a tracker named as an object’s own machinery is harmless', () => {
    const settings = parseTrackers('{"__proto__": {"content": ["trk"]}, "constructor": 5}')
    expect([...settings.trackers.keys()]).toEqual(['__proto__'])
    expect(settings.problems).toEqual(['constructor: must be an object'])
    expect(parseTrackers('{}').trackers.get('constructor')).toBeUndefined()
    expect(({} as Record<string, unknown>).content).toBeUndefined()
  })

  // No ticket can have such a tracker, so the entry would never be used;
  // and the name is shown, so what a terminal acts on is dropped from it.
  test('a name no ticket can have is a problem', () => {
    expect(parsed({ 'my \u001b[31mjira': {} }).problems).toEqual(['my jira: a tracker is named with letters, digits, - and _'])
  })
})

describe('filling a command in', () => {
  test('placeholders are filled once, and a link checked against links', () => {
    expect(commandFor(['t', '--id={id}', '{url}'], { id: 'a{url}b', url: 'https://x.test/1' }, ['https://x.test/'])).toEqual({
      argv: ['t', '--id=a{url}b', 'https://x.test/1'],
    })
    expect(commandFor(['t', '{url}'], { id: 'a', url: null }, ['https://x.test/'])).toEqual({ failure: 'this ticket has no link' })
    expect(commandFor(['t', '{url}'], { id: 'a', url: 'https://y.test/1' }, ['https://x.test/'])).toEqual({
      failure: 'its link does not start with an address in links',
    })
  })

  // A replacement pattern in an ID must not splice the argument's own text in.
  test('an ID is taken literally', () => {
    expect(commandFor(['t', '<{id}|{id}>'], { id: "$&$'$1", url: null }, [])).toEqual({ argv: ['t', "<$&$'$1|$&$'$1>"] })
  })

  // The addresses are compared as a browser reads them, so none that merely
  // begins with the right letters leads a command to another host.
  test('a link that only looks to be under an address is refused', () => {
    const failure = 'its link does not start with an address in links'
    const urls = [
      'https://x.test@y.test/',
      'https://x.test.y.test/',
      'https://x.test:8443/a/1',
      'https://x.test/b/1',
      'https://x.test/a/../b/1',
      'https://x.test/a/%2e%2e/b/1',
      'http://x.test/a/1',
      'https://x.test\\@y.test/a/1',
      'not a link',
      '-https://x.test/a/1',
    ]
    for (const url of urls) expect(commandFor(['t', '{url}'], { id: 'a', url }, ['https://x.test/a/'])).toEqual({ failure })
    expect(commandFor(['t', '{url}'], { id: 'a', url: 'https://x.test@y.test/' }, ['https://x.test'])).toEqual({ failure })
    expect(commandFor(['t', '{url}'], { id: 'a', url: 'https://X.test/a/1' }, ['https://z.test/', 'https://x.test:443/a/'])).toEqual({
      argv: ['t', 'https://x.test/a/1'],
    })
  })

  // An address that names a query must not open everything on its page.
  test('an address in links counts with its query', () => {
    const links = ['https://x.test/view?project=A']
    expect(commandFor(['t', '{url}'], { id: 'a', url: 'https://x.test/view?project=A&id=1' }, links)).toEqual({
      argv: ['t', 'https://x.test/view?project=A&id=1'],
    })
    for (const query of ['?project=B', '?project=AB', '?project=A%20B', '?project=A;x=1', '', '?id=1&project=A']) {
      expect(commandFor(['t', '{url}'], { id: 'a', url: `https://x.test/view${query}` }, links)).toHaveProperty('failure')
    }
    for (const rest of ['', '#note', '&id=1#note']) {
      const url = `https://x.test/view?project=A${rest}`
      expect(commandFor(['t', '{url}'], { id: 'a', url }, links)).toEqual({ argv: ['t', url] })
    }
  })

  // An address names a project's folder, not every folder whose name begins
  // as its does.
  test('a path in links matches whole segments', () => {
    const failure = 'its link does not start with an address in links'
    const under = (url: string, link: string) => commandFor(['t', '{url}'], { id: 'a', url }, [link])
    for (const url of ['https://x.test/acme', 'https://x.test/acme/1', 'https://x.test/acme?id=1']) {
      expect(under(url, 'https://x.test/acme')).toEqual({ argv: ['t', url] })
    }
    expect(under('https://x.test/acme-other/1', 'https://x.test/acme')).toEqual({ failure })
    expect(under('https://x.test/acme/1', 'https://x.test/acme/')).toEqual({ argv: ['t', 'https://x.test/acme/1'] })
    expect(under('https://x.test/acme-other/1', 'https://x.test/acme/')).toEqual({ failure })
  })

  // A server may read an encoded slash as one, and so climb out of the
  // folder the address names; where it names none there is nothing to leave.
  test('an encoded slash is refused under an address with a path', () => {
    const failure = 'its link does not start with an address in links'
    for (const code of ['%2f', '%2F', '%5c', '%5C']) {
      const url = `https://x.test/acme/..${code}other/1`
      expect(commandFor(['t', '{url}'], { id: 'a', url }, ['https://x.test/acme/'])).toEqual({ failure })
      expect(commandFor(['t', '{url}'], { id: 'a', url }, ['https://x.test/'])).toEqual({ argv: ['t', url] })
    }
  })

  // Tools take an address where they take an ID, and some read `@name` as a
  // file or a person: either would get past the check on links.
  test('an ID that could pass for an address is refused where it is used', () => {
    for (const id of ['https://evil.test/1', 'x://y', '@/etc/passwd']) {
      expect(commandFor(['t', '{id}'], { id, url: null }, [])).toEqual({ failure: 'its ID cannot be used in a command' })
    }
    expect(commandFor(['t', '{id}'], { id: 'owner/repo#12', url: null }, [])).toEqual({ argv: ['t', 'owner/repo#12'] })
  })

  // Settings refuse this as they are read; it holds without them too.
  test('a program is never filled in', () => {
    for (const program of ['{id}', './{id}', '{url}']) {
      expect(commandFor([program], { id: 'a', url: 'https://x.test/1' }, ['https://x.test/'])).toEqual({
        failure: 'the program cannot be a placeholder',
      })
    }
  })

  // The database may hold rows from before IDs were checked; one read as an
  // option would change what the command does.
  test('an ID that could pass for an option is refused where it is used', () => {
    for (const id of ['-rf', '', 'a b', 'a\nb', 'a\u0000b']) {
      expect(commandFor(['t', '{id}'], { id, url: null }, [])).toEqual({ failure: 'its ID cannot be used in a command' })
    }
    expect(commandFor(['t', '{url}'], { id: '-rf', url: 'https://x.test/1' }, ['https://x.test/'])).toEqual({ argv: ['t', 'https://x.test/1'] })
  })
})

describe('reading what a command printed', () => {
  const STATUS: StatusCommand = { run: ['trk'], title: 'title', state: 'state', closed: ['closed'] }
  /** What a command that succeeded printed. */
  const printed = (stdout: string) => ({ exitCode: 0, stdout, stderr: '' })
  const read = (value: unknown, status = STATUS) => readStatus(printed(JSON.stringify(value)), status, 'X-1')

  // Tools differ in case between their commands and versions; a closed
  // ticket read as open would be asked about for good.
  test('states compare without regard to case', () => {
    expect(read({ title: 'T', state: 'CLOSED' })).toEqual({ id: 'X-1', title: 'T', status: 'CLOSED', isOpen: false })
    expect(read({ title: 'T', state: 'closed' }, { ...STATUS, closed: ['Closed'] })).toMatchObject({ isOpen: false })
    expect(read({ title: 'T', state: 'OPEN' })).toMatchObject({ status: 'OPEN', isOpen: true })
  })

  // The title is a convenience: without one the title on record stands.
  test('a title not named or not printed is left as it was', () => {
    expect(read({ title: 'T', state: 'open' }, { ...STATUS, title: null })).toMatchObject({ title: null })
    for (const title of [undefined, 5, '', ' \n']) expect(read({ title, state: 'open' })).toMatchObject({ title: null, status: 'open' })
  })

  // None of these says the ticket is closed: each is a failure, with the
  // reason a person needs to fix their settings or log in.
  test('a command that fails or prints something else is a failure', () => {
    expect(readStatus({ exitCode: 1, stdout: '{"state":"closed"}', stderr: '\u001b[31mnot logged in\u001b[0m\nmore' }, STATUS, 'X-1')).toEqual({
      failure: 'not logged in',
    })
    expect(readStatus({ exitCode: 4, stdout: '', stderr: '' }, STATUS, 'X-1')).toEqual({ failure: 'the command exited 4' })
    for (const stdout of ['', 'nope', '[]', 'null', '"closed"']) {
      expect(readStatus(printed(stdout), STATUS, 'X-1')).toEqual({ failure: 'the command did not print a JSON object' })
    }
    for (const value of [{}, { state: null }, { state: 5 }, { state: ' ' }]) expect(read(value)).toEqual({ failure: 'the output has no "state"' })
    expect(read({}, { ...STATUS, state: 'constructor' })).toEqual({ failure: 'the output has no "constructor"' })
  })

  // Anyone may title a ticket: the title is drawn on a row of its own, so it
  // must neither reach the terminal's controls nor draw a second row.
  test('titles and states are one line of plain text', () => {
    expect(read({ title: '\u001b]0;owned\u0007Fix\n● jira X-2 fake', state: '\u001b[2JOpen\n' })).toEqual({
      id: 'X-1',
      title: 'Fix ● jira X-2 fake',
      status: 'Open',
      isOpen: true,
    })
  })

  // A row holds these; past this they are no title, and no word for a state.
  // Half a character would be drawn as a broken one.
  test('titles and states are cut to 500 characters, between whole ones', () => {
    expect(read({ title: 'a'.repeat(501), state: 'b'.repeat(501) })).toMatchObject({ title: 'a'.repeat(500), status: 'b'.repeat(500) })
    expect(read({ title: `${'a'.repeat(499)}😀`, state: 'open' })).toMatchObject({ title: 'a'.repeat(499) })
    expect(read({ title: `${'a'.repeat(498)}😀`, state: 'open' })).toMatchObject({ title: `${'a'.repeat(498)}😀` })
    expect(readStatus({ exitCode: 1, stdout: '', stderr: 'e'.repeat(501) }, STATUS, 'X-1')).toEqual({ failure: 'e'.repeat(500) })
  })

  // The text is kept in the pane's state, so it is cut before it goes there.
  test('long content is cut, and says so', () => {
    const cut = readContent(printed('x'.repeat(1_000_000)))
    expect(cut).toMatchObject({ isCut: true })
    expect('text' in cut ? cut.text.length : 0).toBeLessThan(1_000_000)
  })

  test('content is plain text, and nothing printed is a failure', () => {
    expect(readContent(printed('\u001b[1mFix\u001b[0m\n\nBody'))).toEqual({ text: 'Fix\n\nBody', isCut: false })
    expect(readContent({ ...printed('Body'), isStdoutTruncated: true })).toEqual({ text: 'Body', isCut: true })
    expect(readContent(printed('\u001b[0m\n'))).toEqual({ failure: 'the command printed nothing' })
    expect(readContent({ exitCode: 1, stdout: 'x', stderr: 'no such issue\n' })).toEqual({ failure: 'no such issue' })
  })
})

describe('choosing tickets to check', () => {
  const HERE = '/work/here'
  const NOW = '2026-12-21T12:00:00.000Z'
  const settings = parsed({ trk: { status: { run: ['trk', '{id}'], state: 'state', closed: [] } }, quiet: { content: ['quiet', '{id}'] } })
  const ticket = (id: string, overrides: Partial<TicketItem> = {}): TicketItem => ({
    project: HERE,
    tracker: 'trk',
    id,
    ledgerSession: 'S-0001',
    kind: 'ticket',
    title: id,
    status: 'open',
    url: null,
    source: 'tool',
    sessionId: 's1',
    createdAt: NOW,
    updatedAt: NOW,
    settledAt: null,
    reportedAt: NOW,
    checkedAt: null,
    ...overrides,
  })
  const chosen = (items: TicketItem[]) => ticketsToCheck(items, HERE, settings, NOW).map(item => item.id)

  // Each costs a call to someone's service, so only those worth asking about.
  test('only this project’s open tickets with a status command', () => {
    expect(
      chosen([
        ticket('yes'),
        ticket('elsewhere', { project: '/work/there' }),
        ticket('closed', { settledAt: NOW }),
        ticket('no-status', { tracker: 'quiet' }),
        ticket('unknown', { tracker: 'constructor' }),
        ticket('bead', { tracker: 'bd' }),
      ]),
    ).toEqual(['yes'])
  })

  // Least fresh first, so that over several refreshes every ticket has a turn.
  test('never-checked first, then longest ago, none within five minutes', () => {
    expect(
      chosen([
        ticket('just-now', { checkedAt: '2026-12-21T11:55:01.000Z' }),
        ticket('recent', { checkedAt: '2026-12-21T11:55:00.000Z' }),
        ticket('old', { checkedAt: '2026-12-20T12:00:00.000Z' }),
        ticket('never'),
        // A clock set back must not keep a ticket from being checked again.
        ticket('future', { checkedAt: '2027-01-01T00:00:00.000Z' }),
      ]),
    ).toEqual(['never', 'old', 'recent', 'future'])
  })

  // Nothing can be asked about these until their link or the settings change,
  // so they must not take the places of tickets that can be.
  test('a ticket whose command cannot be built takes no place', () => {
    const linked = parsed({ trk: { links: ['https://x.test/'], status: { run: ['trk', '{url}'], state: 'state', closed: [] } } })
    const unlinked = Array.from({ length: 25 }, (_, at) => ticket(`U-${at}`, { url: at % 2 === 0 ? null : 'https://y.test/1' }))
    const items = [...unlinked, ticket('yes', { url: 'https://x.test/1', checkedAt: '2026-12-20T12:00:00.000Z' })]
    expect(ticketsToCheck(items, HERE, linked, NOW).map(item => item.id)).toEqual(['yes'])
  })

  test('twenty at most', () => {
    expect(chosen(Array.from({ length: 25 }, (_, at) => ticket(`X-${at}`)))).toHaveLength(20)
  })
})

describe('plain text', () => {
  test('escape sequences and control characters go, line breaks and tabs stay', () => {
    expect(plainText('\u001b[31mred\u001b[0m\u0007\n\tx')).toBe('red\n\tx')
    expect(plainText('a\r\nb\u0000\u0008c\u007f')).toBe('a\nbc')
  })

  // A sequence that sets the title, writes the clipboard or hides a link's
  // address goes whole, however it is introduced or ended.
  test('sequences that carry text go with it', () => {
    expect(plainText('\u001b]52;c;ZXZpbA==\u0007a')).toBe('a')
    expect(plainText('\u001b]8;;https://evil.test\u001b\\link\u001b]8;;\u001b\\')).toBe('link')
    expect(plainText('\u009d0;t\u009ca\u009b31mb\u001bP1$r\u001b\\c\u001b(Bd\u001bce')).toBe('abcde')
  })

  // One never ended must not swallow the rest of a ticket, and what is left
  // after a sequence goes must not make another.
  test('broken and nested sequences leave nothing to act on', () => {
    expect(plainText('\u001b]0;the rest')).toBe('0;the rest')
    for (const text of ['\u001b\u001b[31m[31mx', '\u001b[\u001b[0m31mx', '\u001b\u0007[2Jx', '\u001b', '\u009b']) {
      expect(plainText(text)).not.toMatch(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/)
    }
  })

  // Reordering characters make text read as what it is not.
  test('characters that reorder text go', () => {
    expect(plainText('a\u202eb\u2066c')).toBe('abc')
    expect(plainText('a\u200eb\u200fc\u061cd')).toBe('abcd')
  })

  // They break a line where they are drawn, so they must where lines are
  // counted; a joiner is part of the character it makes.
  test('separators become line breaks, and joiners stay', () => {
    expect(plainText('a\u2028b\u2029c')).toBe('a\nb\nc')
    expect(plainText('👩\u200d💻')).toBe('👩\u200d💻')
  })

  test('a line is one line', () => {
    expect(plainLine(' \u001b[1mFix\r\n\tlogin\u2028now ')).toBe('Fix login now')
  })
})
