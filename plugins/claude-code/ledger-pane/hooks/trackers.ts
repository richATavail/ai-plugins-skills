/**
 * The commands a person configures to ask a tracker about its tickets: what
 * their settings say, filling a command in for one ticket, which tickets to
 * ask about, and reading what a command printed. Pure: it is given the
 * settings' text and does not know where it came from, and it runs nothing,
 * so any host can supply both. It names no tracker's tool.
 */
import type { CommandResult, Item, LiveTracker, TicketItem } from '../types'
import { BEADS } from './beads.ts'
import { DETAIL_LENGTH, cutTo, isOutstanding } from './model.ts'
import type { TicketState } from './store.ts'
import { isPlainHttps, isPlainId, isTrackerName } from './tickets.ts'

/** The command that prints a ticket's status as a JSON object, and how to read it. */
export type StatusCommand = {
  // An argument list, in which `{id}` and `{url}` are filled in.
  run: string[]
  // The object's field that holds the title; null leaves the title on record.
  title: string | null
  // The field that holds the state, the tracker's own word.
  state: string
  // The states that mean closed, compared without regard to case.
  closed: string[]
}

/** What the person configured of one tracker; a command left out is null. */
export type TrackerCommands = {
  // The `https` addresses a ticket's link must be under to be used.
  links: string[]
  status: StatusCommand | null
  // The argument list that prints a ticket's content, filled in as `run` is.
  content: string[] | null
}

/** The settings as read: each sound entry by its tracker's name, and what is wrong with the others. */
export type TrackerSettings = { trackers: ReadonlyMap<string, TrackerCommands>; problems: string[] }

/** What a ticket's content reads as: plain text, and whether the rest of it was left out. */
export type Content = { text: string; isCut: boolean }

/** The settings of a person who has none. */
export const NO_SETTINGS: TrackerSettings = { trackers: new Map(), problems: [] }

/** How long after a ticket was last asked about it is left alone. */
const RECHECK_MS = 5 * 60_000

/** How many tickets one refresh asks about, since each costs a command. */
const CHECKED_AT_MOST = 20

/** The most of a title, status or reason that is kept: each is drawn on a row. */
const LINE_LENGTH = 500

/**
 * What a terminal may act on, in the order tried: a sequence that carries
 * text of its own (a window title, the clipboard, a link's address) up to
 * its end; one that styles or moves (CSI); any other escape; a control
 * character left over, but for line breaks and tabs; and the characters that
 * reorder the text around them. A sequence carrying text that is never ended
 * loses only its opening, so it cannot swallow what follows.
 */
const ACTED_ON = new RegExp(
  [
    String.raw`(?:\x1b[P\]X^_]|[\x90\x98\x9d-\x9f])[^\x07\x1b\x90\x98\x9c-\x9f]*(?:\x07|\x1b\\|\x9c)`,
    String.raw`(?:\x1b\[|\x9b)[0-?]*[ -/]*[@-~]`,
    String.raw`\x1b[ -/]*[0-~]`,
    String.raw`[^\P{Cc}\n\t]`,
    String.raw`[\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]`,
  ].join('|'),
  'gu',
)

/**
 * Text from a tracker as it may be shown or given to Claude: escape
 * sequences, control characters and reordering characters dropped, line
 * breaks and tabs kept. Whoever may write a ticket could otherwise act on
 * the terminal it is read in. Unicode's line and paragraph separators become
 * line breaks, so that what counts lines counts them. Zero-width joiners
 * stay: they are part of real text.
 */
export const plainText = (text: string): string => text.replace(ACTED_ON, '').replace(/[\u2028\u2029]/g, '\n')

/** The same on one line, for a title or status: a line break there would draw what passes for another row. */
export const plainLine = (text: string): string => plainText(text).replace(/\s+/g, ' ').trim()

/** Why something failed, as it may be shown: one line of plain text, and no more than a row holds. */
export const plainReason = (text: string): string => cutTo(plainLine(text), LINE_LENGTH)

/**
 * What a command printed of a ticket, as it may be shown, cut to what the
 * pane can hold. `isTruncated` says the host already left some of it out.
 */
export const plainContent = (printed: string, isTruncated: boolean): Content => {
  const text = plainText(printed)

  return { text: cutTo(text, DETAIL_LENGTH), isCut: isTruncated || text.length > DETAIL_LENGTH }
}

/** A JSON object, as opposed to a list, null or a plain value. */
const isObject = (value: unknown): value is Readonly<Record<string, unknown>> =>
  typeof value === 'object' && value !== null && !Array.isArray(value)

/** An object's own field, so that a name every object inherits reads as absent. */
const own = (value: Readonly<Record<string, unknown>>, field: string): unknown =>
  Object.hasOwn(value, field) ? value[field] : undefined

const isTextList = (value: unknown): value is string[] => Array.isArray(value) && value.every(one => typeof one === 'string')

/** An argument list that names a program. */
const isCommand = (value: unknown): value is string[] => isTextList(value) && (value[0] ?? '') !== ''

const PLACEHOLDER = /\{(id|url)\}/g

/** Whether any of the arguments holds the placeholder named. */
const uses = (argv: readonly string[], placeholder: 'id' | 'url'): boolean => argv.some(one => one.includes(`{${placeholder}}`))

/** Whether a command would leave its program to whoever names a ticket. */
const isProgramFilled = (argv: readonly string[]): boolean => uses(argv.slice(0, 1), 'id') || uses(argv.slice(0, 1), 'url')

const PROGRAM_FILLED = 'the program cannot be a placeholder'

const SHELLS: ReadonlySet<string> = new Set(['sh', 'bash', 'zsh', 'dash', 'ksh', 'fish'])

/** Programs of Windows' that read all that follows them as code, or may. */
const READS_ALL: ReadonlySet<string> = new Set(['cmd', 'powershell', 'pwsh', 'wsl'])

/** Whether an argument names one of these programs, by itself or by its path, which on Windows may have other strokes and an ending. */
const isOneOf = (programs: ReadonlySet<string>, argument: string): boolean =>
  programs.has(argument.replace(/^.*[\\/]/s, '').toLowerCase().replace(/\.exe$/, ''))

/** Whether an argument has something to be filled in. */
const isFilled = (argument: string): boolean => uses([argument], 'id') || uses([argument], 'url')

/** Whether a command would fill something in after a program that would read it as code, whatever comes between. */
const isFilledAfterWindowsShell = (argv: readonly string[]): boolean => {
  // Windows runs a batch file through `cmd`.
  const at = argv.findIndex(one => isOneOf(READS_ALL, one) || /\.(?:cmd|bat)$/i.test(one))

  return at !== -1 && argv.slice(at).some(isFilled)
}

/**
 * Whether a command would put an ID or link inside the command text of a
 * shell, which reads it as code: `X;touch${IFS}f` is a fit ID and would run.
 * The text is what follows a cluster of options with a `c` in it (`-c`,
 * `-lc`), or `fish`'s long forms of it, past any further options and the
 * value `-o` takes. A shell is looked for among all the arguments, since
 * another program may start it (`env sh -c …`). What comes after the text
 * reaches the shell as arguments, not code, and may be filled in.
 */
const isShellTextFilled = (argv: readonly string[]): boolean => {
  const shell = argv.findIndex(one => isOneOf(SHELLS, one))
  if (shell === -1) return false

  return argv.some((option, at) => {
    if (at <= shell || !/^-(?:[a-z]*c|-(?:init-)?command(?:=|$))/i.test(option)) return false
    let text = at
    while (/^[-+]/.test(argv[text] ?? '')) {
      if (isFilled(argv[text] ?? '')) return true
      text += /^[-+][a-z]*o[a-z]*$/i.test(argv[text] ?? '') ? 2 : 1
    }
    return isFilled(argv[text] ?? '')
  })
}

const SHELL_TEXT_FILLED = "a placeholder cannot be inside a shell's command text; pass it as an argument"

const WINDOWS_SHELL_FILLED = 'a placeholder cannot come after cmd, powershell, pwsh, wsl or a .cmd or .bat file, which may read it as code'

/** Checks one entry: the commands it gives, or what is wrong with it. */
const commandsOf = (entry: unknown): TrackerCommands | { problem: string } => {
  if (!isObject(entry)) return { problem: 'must be an object' }
  const status = own(entry, 'status') ?? null
  const content = own(entry, 'content') ?? null
  const links = own(entry, 'links') ?? []
  let checked: StatusCommand | null = null
  if (status !== null) {
    if (!isObject(status)) return { problem: 'status must be an object' }
    const [run, title, state, closed] = [own(status, 'run'), own(status, 'title') ?? null, own(status, 'state'), own(status, 'closed')]
    if (!isCommand(run)) return { problem: 'status.run must be a list of text' }
    if (typeof state !== 'string' || state === '' || !isTextList(closed)) return { problem: 'status needs state and closed' }
    if (title !== null && typeof title !== 'string') return { problem: 'status.title must be text' }
    checked = { run, title, state, closed }
  }
  if (content !== null && !isCommand(content)) return { problem: 'content must be a list of text' }
  if (!isTextList(links) || !links.every(isPlainHttps)) return { problem: 'links must be https addresses' }
  const commands = [...(checked === null ? [] : [checked.run]), ...(content === null ? [] : [content])]
  if (commands.some(isProgramFilled)) return { problem: PROGRAM_FILLED }
  if (commands.some(isShellTextFilled)) return { problem: SHELL_TEXT_FILLED }
  if (commands.some(isFilledAfterWindowsShell)) return { problem: WINDOWS_SHELL_FILLED }
  if (links.length === 0 && commands.some(argv => uses(argv, 'url'))) {
    return { problem: 'links is needed, since a command uses {url}' }
  }

  return { links, status: checked, content }
}

const ENTRY_KEYS: ReadonlySet<string> = new Set(['status', 'content', 'links'])
const STATUS_KEYS: ReadonlySet<string> = new Set(['run', 'title', 'state', 'closed'])

/** How many of an entry's unknown keys are named, and how much of each: enough to find a slip by. */
const NAMED_KEYS = 5
const NAMED_LENGTH = 30

/** The keys of an entry, and of its status, that mean nothing here, or null when there are none. */
const unknownKeys = (entry: unknown): string | null => {
  if (!isObject(entry)) return null
  const status = own(entry, 'status')
  const unknown = [
    ...Object.keys(entry).filter(key => !ENTRY_KEYS.has(key)),
    ...(isObject(status) ? Object.keys(status).filter(key => !STATUS_KEYS.has(key)).map(key => `status.${key}`) : []),
  ]
  if (unknown.length === 0) return null
  const named = unknown.slice(0, NAMED_KEYS).map(key => {
    const plain = plainLine(key)
    const shown = JSON.stringify(plain.length > NAMED_LENGTH ? `${cutTo(plain, NAMED_LENGTH)}…` : plain)
    // Such a key may read as a right one.
    return plain === key && !/[\p{Cf}]/u.test(key) ? shown : `${shown} (with hidden characters or spaces)`
  })
  const more = unknown.length - named.length

  return `unknown ${unknown.length === 1 ? 'key' : 'keys'} ${named.join(', ')}${more > 0 ? ` and ${more} more` : ''}`
}

/**
 * Reads the person's tracker settings, a JSON object of an entry per
 * tracker. An entry that does not hold up is left out, with a problem that
 * names it and says what to fix; the others are kept. A key that is not
 * known, a slip most likely, is a problem too, but does not cost the entry.
 * Nothing the text holds makes it throw.
 */
export const parseTrackers = (text: string): TrackerSettings => {
  let parsed: unknown
  try {
    parsed = JSON.parse(text)
  } catch {
    return { trackers: new Map(), problems: ['the tracker settings are not valid JSON'] }
  }
  if (!isObject(parsed)) return { trackers: new Map(), problems: ['the tracker settings must be an object naming each tracker'] }
  const trackers = new Map<string, TrackerCommands>()
  const problems: string[] = []
  for (const [given, entry] of Object.entries(parsed)) {
    // In lowercase, as a ticket's tracker is recorded.
    const name = given.trim().toLowerCase()
    const commands = commandsOf(entry)
    if (name === BEADS.name) problems.push(`${name}: built in, and cannot be redefined`)
    else if (!isTrackerName(name)) problems.push(`${plainLine(name)}: a tracker is named with letters, digits, - and _`)
    else if (trackers.has(name)) problems.push(`${name}: named more than once`)
    else {
      if ('problem' in commands) problems.push(`${name}: ${commands.problem}`)
      else trackers.set(name, commands)
      const unknown = unknownKeys(entry)
      if (unknown !== null) problems.push(`${name}: ${unknown}`)
    }
  }

  return { trackers, problems }
}

/**
 * Whether a link is under an address of `links`: of the same origin, its
 * path the address's or beneath it, by whole segments, so `/acme` does not
 * take in `/acme-other`. Under an address with a query, the link's path is the
 * same and its query begins with the address's, by whole fields. Both are
 * compared parsed, since as text `https://x.test@evil.test/` starts with
 * `https://x.test`.
 *
 * An encoded slash or backslash is refused where the address has a path: a
 * server may read `/acme/..%2fother` as `/other`.
 */
const isUnder = (url: URL, link: string): boolean => {
  const address = new URL(link)
  if (url.origin !== address.origin) return false
  if (address.pathname !== '/' && /%2f|%5c/i.test(url.pathname)) return false
  if (address.search !== '') {
    return url.pathname === address.pathname && (url.search === address.search || url.search.startsWith(`${address.search}&`))
  }
  const folder = address.pathname.endsWith('/') ? address.pathname : `${address.pathname}/`

  return url.pathname === address.pathname || url.pathname.startsWith(folder)
}

/**
 * Whether an ID may be filled into a command. Besides what is refused when
 * one is recorded, it must not pass for an address, which tools take where
 * they take an ID and which would get past `links`, nor for `@name`, which
 * some read as a file.
 */
const isFillableId = (id: string): boolean => isPlainId(id) && !id.includes('://') && !id.startsWith('@')

/**
 * Fills `{id}` and `{url}` into a command's arguments for one ticket, or says
 * why it must not be run. Each argument is filled in one pass, so a
 * placeholder's text within an ID stays as it is. The ID and link are checked
 * though they were when recorded, since the database may hold older rows: an
 * argument that starts with `-` would pass for an option. The program is
 * never filled in. `links` are the tracker's, as {@link parseTrackers}
 * checked them.
 */
export const commandFor = (
  argv: readonly string[],
  ticket: { id: string; url: string | null },
  links: readonly string[],
): { argv: string[] } | { failure: string } => {
  if (isProgramFilled(argv)) return { failure: PROGRAM_FILLED }
  if (uses(argv, 'id') && !isFillableId(ticket.id)) return { failure: 'its ID cannot be used in a command' }
  let url = ''
  if (uses(argv, 'url')) {
    if (ticket.url === null) return { failure: 'this ticket has no link' }
    const link = isPlainHttps(ticket.url) ? new URL(ticket.url) : null
    if (link === null || !links.some(one => isUnder(link, one))) return { failure: 'its link does not start with an address in links' }
    url = link.href
  }

  return { argv: argv.map(one => one.replace(PLACEHOLDER, (_whole, name: string) => (name === 'id' ? ticket.id : url))) }
}

/** Why a command that ran failed: the first line it gave as the reason, else its exit code. */
const reasonOf = (ran: CommandResult): string =>
  plainReason(plainText(ran.stderr).trim().split('\n')[0] ?? '') || `the command exited ${ran.exitCode}`

/**
 * What a status command said of the ticket `id`, or why it said nothing. A
 * failure is never read as closed: a login that expired looks the same as a
 * ticket that is gone. The title and state are cut to what a row holds.
 */
export const readStatus = (ran: CommandResult, status: StatusCommand, id: string): TicketState | { failure: string } => {
  if (ran.exitCode !== 0) return { failure: reasonOf(ran) }
  let printed: unknown
  try {
    printed = JSON.parse(ran.stdout)
  } catch {
    printed = undefined
  }
  if (!isObject(printed)) return { failure: 'the command did not print a JSON object' }
  const given = own(printed, status.state)
  const state = typeof given === 'string' ? plainLine(given) : ''
  if (state === '') return { failure: `the output has no ${JSON.stringify(status.state)}` }
  const title = status.title === null ? undefined : own(printed, status.title)

  return {
    id,
    title: typeof title === 'string' ? cutTo(plainLine(title), LINE_LENGTH) || null : null,
    status: cutTo(state, LINE_LENGTH),
    isOpen: !status.closed.some(one => one.trim().toLowerCase() === state.toLowerCase()),
  }
}

/** What a content command printed, as it may be shown, or why there is nothing to show. */
export const readContent = (ran: CommandResult): Content | { failure: string } => {
  if (ran.exitCode !== 0) return { failure: reasonOf(ran) }
  const content = plainContent(ran.stdout, ran.isStdoutTruncated === true)

  return content.text.trim() === '' ? { failure: 'the command printed nothing' } : content
}

/**
 * Whether a ticket was asked about too lately to ask again. A check dated
 * after `now` does not count, or a clock set back would hold the ticket off.
 */
const isLatelyChecked = (item: TicketItem, now: string): boolean => {
  if (item.checkedAt === null) return false
  const age = Date.parse(now) - Date.parse(item.checkedAt)

  return age >= 0 && age < RECHECK_MS
}

/**
 * Whether a tracker's status command can be run for a ticket at all. Where
 * it cannot, for want of a link under `links` say, the tracker is never heard
 * from, whatever is configured. `command` is undefined where there is none.
 */
export const isCheckable = (ticket: TicketItem, command: Pick<LiveTracker, 'run' | 'links'> | undefined): boolean =>
  command !== undefined && !('failure' in commandFor(command.run, ticket, command.links))

/** The trackers with a status command, as the pane is told of them. */
export const liveTrackersOf = (settings: TrackerSettings): LiveTracker[] =>
  [...settings.trackers].flatMap(([name, { status, links }]) => (status === null ? [] : [{ name, run: status.run, links }]))

/**
 * The tickets one refresh asks about: the project's open ones whose tracker
 * has a status command that can be run for them, those never checked first
 * and then the longest ago, so that every ticket has its turn over several
 * refreshes. One that cannot be asked about is left out before the count is
 * limited, or it would keep out others.
 */
export const ticketsToCheck = (items: readonly Item[], project: string, settings: TrackerSettings, now: string): TicketItem[] => {
  const live = liveTrackersOf(settings)

  return items
    .filter((item): item is TicketItem => item.kind === 'ticket')
    .filter(item => item.project === project && isOutstanding(item) && !isLatelyChecked(item, now))
    .filter(item => isCheckable(item, live.find(one => one.name === item.tracker)))
    // Times are ISO 8601 in UTC, which sort as text, and '' before them all.
    .sort((a, b) => ((a.checkedAt ?? '') < (b.checkedAt ?? '') ? -1 : (a.checkedAt ?? '') > (b.checkedAt ?? '') ? 1 : 0))
    .slice(0, CHECKED_AT_MOST)
}
