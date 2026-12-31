/**
 * Telling the person on their phone that a decision waits, by Claude Code's own
 * notification. Pure, so `notify.test.ts` covers it without a session;
 * `register.tsx` looks when one is due and sends it, with nobody waiting.
 */
import type { PromptOrigin } from 'claude-code'
import type { DecisionItem } from '../types'
import { labels } from './links.ts'
import { clip, isHeld } from './model.ts'

/** The file, in the ledger's folder, that is there while the person wants none. foreman reads and sets the same one. */
export const NO_NOTIFICATIONS_FILE = 'no-notifications'

/** The file, in the ledger's folder, that holds what became of the last one, in whichever chat: the person is shown nothing otherwise when none comes. */
export const LAST_NOTIFICATION_FILE = 'last-notification.json'

/** How long a decision waits before the person is told: they may be there and answer, and more may follow it. */
export const WAIT_MS = 60_000

/** How long after one notification the next may come. */
export const GAP_MS = 10 * 60_000

/** How often one is tried in a row that fails, as where Claude Code has no such tool, before it is let go. */
export const MOST_TRIES = 5

/** The most that a phone shows of one. */
const LONGEST = 190

/** What the person typed after `/ledger` about notifications: to turn them on or off, or how it stands; null when nothing. */
export const notificationsIn = (args: string): 'on' | 'off' | 'say' | null => {
  const [what, to, ...rest] = args.trim().toLowerCase().split(/\s+/)
  if ((what !== 'notifications' && what !== 'notification') || rest.length > 0) return null
  if (to === undefined) return 'say'

  return to === 'on' || to === 'off' ? to : null
}

/** What became of the last one: when it was tried, in which chat, for which decisions, and what Claude Code answered, or why it was not asked. */
export type LastOne = { at: number; chat: string; decisions: readonly string[]; answer: string }

/** Reads that from its file; null where it holds something else. */
export const readLastOne = (text: string): LastOne | null => {
  try {
    const { at, chat, decisions, answer } = JSON.parse(text) as Partial<Record<keyof LastOne, unknown>>
    if (typeof at !== 'number' || typeof chat !== 'string' || typeof answer !== 'string' || !Array.isArray(decisions)) return null

    return { at, chat, decisions: decisions.filter(one => typeof one === 'string'), answer }
  } catch {
    return null
  }
}

/** What Claude Code answered, in its own words where it gave any. */
export const answerWords = (answer: unknown): string => {
  const { text, deny } = (answer ?? {}) as { text?: unknown; deny?: unknown }
  const said = typeof text === 'string' ? text : typeof deny === 'string' ? `Refused: ${deny}` : (JSON.stringify(answer) ?? 'nothing')

  return clip(said.replace(/\s+/g, ' ').trim(), 300)
}

/** That in words, for the person: `chat` is the one they ask in. */
export const lastOneWords = (last: LastOne | null, chat: string): string => {
  if (last === null) return 'None was tried yet.'
  const when = new Date(last.at)
  const two = (part: number): string => String(part).padStart(2, '0')
  const day = `${when.getFullYear()}-${two(when.getMonth() + 1)}-${two(when.getDate())}`

  return `The last one was tried on ${day} at ${two(when.getHours())}:${two(when.getMinutes())}, ${last.chat === chat ? 'in this chat' : 'in another chat'}, for ${last.decisions.join(', ')}. What came of it: ${last.answer}`
}

/** What is answered to that, by how it stands now. */
export const notificationsWords = (isOn: boolean): string =>
  isOn
    ? 'Notifications are on: when a decision waits for you and you are away, you are told once, on your phone where Remote Control is connected. ' +
      'Claude Code sends them only while "Push when Claude decides" is on in its /config. /ledger notifications off turns them off.'
    : 'Notifications are off, in all your projects: you are not told when a decision waits. /ledger notifications on turns them on.'

/** Whether to look now: `since` is when the first of those that wait was asked, `last` when one was sent or tried, with how long to leave it after that. */
export const isDue = (now: number, since: number, last: { at: number; restMs: number } | null): boolean =>
  now - since >= WAIT_MS && (last === null || now - last.at >= last.restMs)

/**
 * Whether the person wrote a prompt themselves. Claude Code sends many others: that
 * a background task ended, a scheduled prompt, another session's message. Those
 * show nothing of the person being there, and answer nothing in their name.
 */
export const isFromPerson = (origin: PromptOrigin | undefined): boolean =>
  origin?.kind === 'composer' || origin?.kind === 'bridge' || origin?.kind === 'sdk' || origin?.kind === 'slack-ping'

/** Whether a decision still waits for the person. */
export const isWaiting = (item: DecisionItem): boolean => item.status === 'open' && item.answer === null && !isHeld(item)

/** What the phone shows: the question of one, and of several how many. */
export const pushText = (waiting: readonly DecisionItem[]): string => {
  const [only, ...others] = waiting
  const how = 'Type /ledger decisions'
  if (only === undefined || others.length > 0) return `${waiting.length} decisions wait for you. ${how}`
  const lead = 'A decision waits for you: '

  return `${lead}${clip(labels(only.title).replace(/\s+/g, ' ').trim(), LONGEST - lead.length - how.length - 3)} · ${how}`
}

/** What became of one: it was sent; the person is at the terminal, so it is tried again; or nothing sends it here. */
export type Sent = 'sent' | 'later' | 'never'

/** Reads that from what Claude Code answered. */
export const sentBy = (answer: unknown): Sent => {
  const result = (answer as { result?: { pushSent?: unknown; localSent?: unknown; disabledReason?: unknown } } | null)?.result
  if (result?.pushSent === true || result?.localSent === true) return 'sent'

  return result?.disabledReason === 'user_present' ? 'later' : 'never'
}
