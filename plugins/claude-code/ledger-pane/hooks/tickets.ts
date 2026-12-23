/**
 * What the `record_ticket` tool takes, and the detail the pane shows of a
 * ticket when its tracker has nothing to show. Pure, so `tickets.test.ts` covers
 * it without a session. It knows no tracker by name: any may be given.
 */
import type { TicketItem } from '../types'
import { dayLabel, isOutstanding } from './model.ts'

/** One call of the `record_ticket` tool, checked; null for what was not given. */
export type TicketRequest = {
  // In lowercase, since it is part of the ticket's identity.
  tracker: string
  // A single word that does not start with `-`: it may become a command's argument.
  id: string
  // One line, without control characters, as `status` is.
  title: string | null
  // An `https` address, for the same use as the ID.
  url: string | null
  status: string | null
  isOpen: boolean | null
}

/** The `record_ticket` tool's input schema, as the model reads it. */
export const TICKET_SCHEMA = {
  type: 'object',
  properties: {
    tracker: { type: 'string', description: 'the tracker the ticket is in, by name: github, gitlab, jira, azure, …, or bd for a bead' },
    id: { type: 'string', description: "the ticket's ID in that tracker, such as PROJ-41 or owner/repo#12, or the bead's" },
    title: { type: 'string', description: "the ticket's title; needed the first time it is recorded, but not for a bead" },
    url: { type: 'string', description: 'the https address the tracker shows it at' },
    status: { type: 'string', description: "its status in the tracker's own word, such as In Progress" },
    is_open: {
      type: 'boolean',
      description: 'whether it is still to be done; false once it is closed. A new ticket is open unless this is false',
    },
  },
  required: ['tracker', 'id'],
} as const

/** Whether text is a tracker's name as tickets are recorded under it: in lowercase. */
export const isTrackerName = (text: string): boolean => /^[a-z0-9_-]+$/.test(text)

/**
 * What neither an ID nor a link may hold: white space, a control character,
 * or an invisible formatting one, which could make either read as another.
 */
const UNFIT = /[\s\p{Cc}\p{Cf}]/u

/** Whether text may be a command's argument as an ID: one word, and no option. */
export const isPlainId = (id: string): boolean => id !== '' && !id.startsWith('-') && !UNFIT.test(id)

/**
 * Whether text is an `https` address that leads to the host it reads as
 * leading to. Nothing may stand before an `@` there, as in
 * `https://github.com@evil.test/`, and a backslash is refused because
 * programs differ on whether it ends the host. The parser alone is not
 * enough: it finds a host in `https:///x.test`.
 */
export const isPlainHttps = (text: string): boolean => {
  const authority = /^https:\/\/([^/?#]+)/i.exec(text)?.[1]
  if (authority === undefined || authority.includes('@') || text.includes('\\') || UNFIT.test(text)) return false
  try {
    return new URL(text).hostname !== ''
  } catch {
    // What no parser takes is no address.
    return false
  }
}

/** Text on one line without control characters, which a terminal would act on. */
const cleaned = (text: string): string =>
  text
    .replace(/(?!\s)\p{Cc}/gu, '')
    .replace(/\s+/g, ' ')
    .trim()

/**
 * Checks the tool's input, which the model wrote: a ticket to record, or
 * the sentence to refuse it with. Text given empty counts as not given; a
 * value of the wrong type is refused rather than dropped, since the answer
 * would pass for having recorded it.
 */
export const ticketRequest = (input: Readonly<Record<string, unknown>>): TicketRequest | { refusal: string } => {
  const tracker = typeof input.tracker === 'string' ? input.tracker.trim().toLowerCase() : ''
  if (!isTrackerName(tracker)) {
    return { refusal: 'tracker must be a name such as github or jira: letters, digits, - and _.' }
  }
  const id = typeof input.id === 'string' ? input.id.trim() : ''
  if (id === '') return { refusal: 'id is needed: the ID the ticket has in its tracker, as text.' }
  if (!isPlainId(id)) return { refusal: 'id must not start with "-" or contain spaces.' }
  const title = input.title ?? ''
  if (typeof title !== 'string') return { refusal: 'title must be text.' }
  const given = input.url ?? ''
  const url = typeof given === 'string' ? given.trim() : null
  if (url === null || (url !== '' && !isPlainHttps(url))) return { refusal: 'url must be an https address.' }
  const status = input.status ?? ''
  if (typeof status !== 'string') return { refusal: 'status must be text.' }
  const isOpen = input.is_open ?? null
  if (isOpen !== null && typeof isOpen !== 'boolean') return { refusal: 'is_open must be true or false.' }

  return { tracker, id, title: cleaned(title) || null, url: url || null, status: cleaned(status) || null, isOpen }
}

/**
 * All the ledger holds of a ticket, for one its tracker cannot be asked
 * about: its title, its link when it has one, and its last status with the
 * day that was reported. One no status was reported for says whether it is
 * outstanding instead.
 *
 * ```
 * Fix login
 * https://example.atlassian.net/browse/PROJ-41
 * In Progress, as of Dec 21
 * ```
 */
export const ticketDetail = (item: TicketItem): string => {
  const status = item.status || (isOutstanding(item) ? 'Open' : 'Closed')

  return [item.title, ...(item.url === null ? [] : [item.url]), `${status}, as of ${dayLabel(item.reportedAt)}`].join('\n')
}
