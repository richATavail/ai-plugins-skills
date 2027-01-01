/**
 * Telling the person on their phone that a decision waits, by Claude Code's own
 * notification. Claude sends it, since one that the plugin sends does not reach
 * the phone. Pure, so `notify.test.ts` covers it without a session;
 * `register.tsx` asks Claude for it, sees whether it was sent, and wakes Claude
 * where it was not, with nobody waiting.
 */
import type { PromptOrigin } from 'claude-code'
import type { DecisionItem } from '../types'
import { labels } from './links.ts'
import { clip, isHeld } from './model.ts'

/** The file, in the ledger's folder, that is there while the person wants none. foreman reads and sets the same one. */
export const NO_NOTIFICATIONS_FILE = 'no-notifications'

/** The folder, in the ledger's, where each chat keeps the steps of its last notifications: nothing else shows why one never came. */
export const STEPS_FOLDER = 'notifications'

/** How many of them are kept, and how many of those are said. */
export const STEPS_KEPT = 40
const STEPS_SAID = 8

/** How long a decision waits before the person is told: they may be there and answer, and more may follow it. */
export const WAIT_MS = 60_000

/** How long after one notification the next may come. */
export const GAP_MS = 10 * 60_000

/** How many of the requests that Claude was given last are kept, to know which one it follows. */
export const REQUESTS_KEPT = 20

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

/** A step of a notification: when, for which decisions, and what happened. */
export type Step = { at: number; decisions: readonly string[]; what: string }

/** Reads them from their file, which throws where it holds something else. */
export const readSteps = (text: string): readonly Step[] => {
  const all: unknown = JSON.parse(text)
  if (!Array.isArray(all)) throw new Error('the file does not hold a list')

  return all.map((one: Partial<Record<keyof Step, unknown>> | null) => {
    const { at, decisions, what } = one ?? {}
    if (typeof at !== 'number' || typeof what !== 'string' || !Array.isArray(decisions)) throw new Error('the file holds something else than steps')

    return { at, decisions: decisions.map(String), what }
  })
}

/** The steps after which one is still to be sent. */
export const RECORDED = 'Recorded.'
export const ASKED = 'Claude was asked to send it.'
export const WAITS = 'Waits for its minute, or for ten after the one before it.'
export const AGAIN = 'Is tried again in a minute.'
export const DUE = 'Due.'
export const TRIED = 'Tried by the plugin, to see whether you are at the terminal.'
export const WAKES = 'Claude is woken to send it.'

/** All of those: one that a chat left at such a step, and that nothing sees to any more, is lost. */
export const UNFINISHED: readonly string[] = [RECORDED, ASKED, WAITS, AGAIN, DUE, TRIED, WAKES]

/** What Claude Code answered, in its own words where it gave any. */
export const answerWords = (answer: unknown): string => {
  const { text, deny } = (answer ?? {}) as { text?: unknown; deny?: unknown }
  const said = typeof text === 'string' ? text : typeof deny === 'string' ? `Refused: ${deny}` : (JSON.stringify(answer) ?? 'nothing')

  return clip(said.replace(/\s+/g, ' ').trim(), 300)
}

/** The last of them in words, a line each, the newest last. */
export const stepsWords = (steps: readonly Step[]): string => {
  if (steps.length === 0) return 'This chat has recorded no decision to tell you of yet.'
  const two = (part: number): string => String(part).padStart(2, '0')
  const lines = steps.slice(-STEPS_SAID).map(({ at, decisions, what }) => {
    const when = new Date(at)

    return `- ${two(when.getMonth() + 1)}-${two(when.getDate())} ${two(when.getHours())}:${two(when.getMinutes())}:${two(when.getSeconds())} ${decisions.join(', ')}: ${what}`
  })

  return ['The last of this chat:', ...lines].join('\n')
}

/** What is answered to that, by how it stands now. */
export const notificationsWords = (isOn: boolean): string =>
  isOn
    ? 'Notifications are on: when a decision waits for you, Claude tells you once, on your phone where Remote Control is connected. ' +
      'Where it did not and you are away, it is woken for that after a minute, which costs a turn. ' +
      'Claude Code sends them only while "Push when Claude decides" is on in its /config. /ledger notifications off turns them off.'
    : 'Notifications are off, in all your projects: you are not told when a decision waits. /ledger notifications on turns them on.'

/** Whether to look now: `since` is when the first of those that wait was asked, `last` when one was sent or tried, with how long to leave it after that. */
export const isDue = (now: number, since: number, last: { at: number; restMs: number } | null): boolean =>
  now - since >= WAIT_MS && (last === null || now - last.at >= last.restMs)

/**
 * Whether the person may have written a prompt themselves, by its origin alone. What a session in the
 * background is started with has that of typed text too, and what a script starts `claude -p` with that of what is
 * written in an editor: see `isPersons` in `register.tsx`, which alone may ask this. Claude Code sends many others: that
 * a background task ended, a scheduled prompt, another session's message. Those
 * show nothing of the person being there, and answer nothing in their name.
 */
export const isFromPerson = (origin: PromptOrigin | undefined): boolean =>
  origin?.kind === 'composer' || origin?.kind === 'bridge' || origin?.kind === 'sdk' || origin?.kind === 'slack-ping'

/** Whether a decision still waits for the person. */
export const isWaiting = (item: DecisionItem): boolean => item.status === 'open' && item.answer === null && !isHeld(item)

/** What each ends with, by which one that Claude sends is known: it may put the rest in words of its own, and a full stop or quotation marks around it. */
const HOW = 'Type /ledger decisions'

/** What the phone shows: the question of one, and of several how many. */
export const pushText = (waiting: readonly { title: string }[]): string => {
  const [only, ...others] = waiting
  if (only === undefined || others.length > 0) return `${waiting.length} decisions wait for you. ${HOW}`
  const lead = 'A decision waits for you: '

  return `${lead}${clip(labels(only.title).replace(/\s+/g, ' ').trim(), LONGEST - lead.length - HOW.length - 3)} · ${HOW}`
}

/** A message without its quotation marks and backticks and the full stops after it, which Claude may add to the words it was given. */
const bare = (message: string): string => message.replace(/["'`“”‘’]/g, '').replace(/[\s.]+$/, '').trimStart()

/** Whether a notification with this message tells of the decisions that wait. */
export const isOurs = (message: unknown): boolean => typeof message === 'string' && bare(message).endsWith(HOW)

/** What Claude was given to send, as it recorded a decision or was woken, and which decisions it tells of. */
export type Request = { message: string; ids: readonly string[] }

/** Which of these, the newest last, Claude followed with this message: the one whose words it has, or else the last. */
export const requestFor = (requests: readonly Request[], message: string): Request | undefined =>
  requests.findLast(one => bare(one.message) === bare(message)) ?? requests.at(-1)

/** How Claude is to send one. Its tool may be known by its name alone, and cannot be called then. */
const sendWords = (message: string): string =>
  `call the tool PushNotification once, with the status "proactive" and exactly the message below. If you know only the name of that tool, load it first.\n\n${message}\n\n`

/** What Claude is asked as it records a decision. */
export const askText = (message: string): string =>
  `Now tell the person that it waits: ${sendWords(message)}` +
  'If you record several decisions together, send only one, after the last, with the message given for that one. Then go on with your work.'

/**
 * What wakes Claude where it sent none for these decisions. It cannot be taken
 * back, and may be read only after Claude sent the one it was asked for first,
 * so it says when nothing is to be done.
 */
export const wakeText = (message: string, ids: readonly string[]): string =>
  `The person may not know yet that a decision waits for them. Send a notification now, unless you sent one with the message below, or for ${ids.join(', ')}, since ${ids.length === 1 ? 'it was' : 'they were'} recorded: then nothing is to be done. One that was answered "Not sent" does not count. To send it, ${sendWords(message)}` +
  'Nothing else is to be done for it. If you were at work, go on with it.'

/** What became of one: it was sent; the person is at the terminal, so it is tried again; or nothing sends it here. */
export type Sent = 'sent' | 'later' | 'never'

/** Reads that from what Claude Code answered. */
export const sentBy = (answer: unknown): Sent => {
  const result = (answer as { result?: { pushSent?: unknown; localSent?: unknown; disabledReason?: unknown } } | null)?.result
  if (result?.pushSent === true || result?.localSent === true) return 'sent'

  return result?.disabledReason === 'user_present' ? 'later' : 'never'
}

/**
 * Whether the answer shows that one can be sent here; null where it shows neither.
 * That the person is at the terminal does not, nor that this one call was refused
 * or failed.
 */
export const isSendableBy = (answer: unknown): boolean | null => {
  const sent = sentBy(answer)
  if (sent === 'sent') return true

  return sent === 'never' && typeof (answer as { result?: { disabledReason?: unknown } } | null)?.result?.disabledReason === 'string' ? false : null
}
