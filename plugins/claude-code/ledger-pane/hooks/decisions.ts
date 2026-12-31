/**
 * `/ledger decisions`: the open decisions, printed in the chat for a person who
 * has no pane, as on a phone, and what they type to answer one. Pure, so
 * `decisions.test.ts` covers it without a session.
 */
import type { DecisionItem, Item, LedgerSession, SessionKey } from '../types'
import { labels } from './links.ts'
import { isHeld, isRaisedElsewhere } from './model.ts'
import type { Ledger, SentAnswer } from './store.ts'

/** What `/ledger decisions` lists: those of this chat's topic, or of the whole project. */
export type Asked = 'topic' | 'project'

/** What the person typed after `/ledger` asks to list; null when it is something else. */
export const decisionsIn = (args: string): Asked | null => {
  const [what, which, ...rest] = args.trim().toLowerCase().split(/\s+/)
  if ((what !== 'decisions' && what !== 'decision') || rest.length > 0) return null
  if (which === undefined) return 'topic'

  return which === 'all' ? 'project' : null
}

/**
 * Text on one line, a link by its words alone: a phone cannot open a file of
 * this computer. What is no code keeps its signs, since `<main>` would be
 * taken for HTML and `*` for a mark, and go.
 */
const shown = (text: string): string =>
  labels(text)
    .replace(/\s+/g, ' ')
    .trim()
    .split(/(`[^`]+`)/)
    .map((part, at) => (at % 2 === 1 ? part : part.replace(/[\\<*_~[]/g, '\\$&')))
    .join('')

/** `1 decision waits`, `2 decisions wait`. */
const waiting = (count: number): string => (count === 1 ? '1 decision waits' : `${count} decisions wait`)

/** The open decisions of this project, in the ledger's order, the newest first. */
const openIn = (items: readonly Item[], project: string): DecisionItem[] =>
  items.filter((item): item is DecisionItem => item.kind === 'decision' && item.project === project && item.status === 'open')

/** That the person answered already, which waits for whoever raised it, or for them to send their batch; null when they have not. */
const answered = (item: DecisionItem): string | null => {
  const answer = isHeld(item) ? item.held : item.answer
  if (answer === null) return null
  const words = shown(answer.kind === 'option' ? answer.option : answer.text)

  return isHeld(item) ? `You answered: ${words}. It is held with your batch, and not sent yet.` : `You answered: ${words}. It is not settled yet.`
}

/** One decision: its question, its options by number, and an answer to copy, which a phone shows with a button for that. */
const entry = (item: DecisionItem): string => {
  const said = answered(item)
  const whose = isRaisedElsewhere(item) ? ' (asked by another agent)' : ''

  return [
    `**${item.id}** · ${shown(item.title)}${whose}`,
    ...(item.options.length === 0 ? [] : [item.options.map((option, at) => `${at + 1}. ${shown(option)}`).join('\n')]),
    ...(said === null ? [] : [said]),
    ...(said === null ? [`\`\`\`\n${item.id}: ${item.options.length === 0 ? 'your answer' : '1'}\n\`\`\``] : []),
  ].join('\n\n')
}

/** How an answer is given, once under the list. */
const HOW = 'To answer, copy the line under it and send it, with the number of the option you want, or with your own words after the colon.'

/**
 * The open decisions as Markdown, which the terminal and the phone draw. In a
 * topic, it says how many more the project has, since they would be missed.
 *
 * ```
 * **1 decision waits for you** in "Parser"
 *
 * **D-7KQ2** · Which store?
 *
 * 1. SQLite
 * 2. plugin store
 * ```
 *
 * @returns The text, and the decisions that are in it.
 */
export const decisionsText = (ledger: Ledger, current: SessionKey, asked: Asked): { text: string; shown: readonly DecisionItem[] } => {
  const all = openIn(ledger.items, current.project)
  const sessions = new Map(ledger.sessions.filter(one => one.project === current.project).map(one => [one.id, one]))
  const topics = new Map(ledger.topics.filter(one => one.project === current.project).map(one => [one.id, one.name]))
  const topicOf = (session: LedgerSession | undefined): string | null => session?.topic ?? null
  const own = topicOf(sessions.get(current.session))
  // Without a topic, a chat has its own ledger session to itself.
  const isHere = (item: DecisionItem): boolean =>
    own === null ? item.ledgerSession === current.session : topicOf(sessions.get(item.ledgerSession)) === own
  const listed = asked === 'project' ? all : all.filter(isHere)
  const more = all.length - listed.length
  const where = asked === 'project' ? 'this project' : own === null ? 'this chat' : JSON.stringify(topics.get(own) ?? own)
  const others = more === 0 ? [] : [`${waiting(more)} elsewhere in this project: /ledger decisions all`]
  if (listed.length === 0) return { text: [`No decision waits for you in ${where}.`, ...others].join('\n\n'), shown: [] }

  // Those that wait for the person before those that wait for an agent.
  const open = listed.filter(item => answered(item) === null)
  const given = listed.filter(item => answered(item) !== null)
  const head = open.length === 0 ? `**No decision waits for you** in ${where}` : `**${waiting(open.length)} for you** in ${where}`

  const text = [head, ...[...open, ...given].map(entry), ...(open.length === 0 ? [] : [HOW]), ...others].join('\n\n')

  return { text, shown: listed }
}

/** An answer the person typed, to a decision that is open. */
export type Typed = { item: DecisionItem; said: SentAnswer }

/** The ID of a decision and a colon, as a line of an answer begins. */
const LEAD = /^[ \t]*(D-[0-9A-Z]{4})[ \t]*:[ \t]*/i

/** The option whose number a match found; undefined where it found none, or the decision has no such option. */
const optionOf = (item: DecisionItem, found: RegExpExecArray | null): string | undefined =>
  found === null ? undefined : item.options[Number(found[1]) - 1]

/**
 * The answers in a prompt that begins as {@link decisionsText} says: `D-7KQ2: 1`,
 * or the ID and words of their own, with a line for each of several. What
 * follows on further lines is of the answer above it; after a number alone on
 * its line it is no answer, but something else for Claude to read. A prompt
 * that begins otherwise only speaks of a decision, and has none.
 */
export const typedAnswers = (prompt: string, items: readonly Item[], project: string): Typed[] => {
  const lines = prompt.trim().split(/\r\n|[\r\n]/)
  if (!LEAD.test(lines[0] ?? '')) return []
  const parts: { id: string; words: string[] }[] = []
  for (const line of lines) {
    const lead = LEAD.exec(line)
    if (lead === null) parts.at(-1)?.words.push(line)
    else parts.push({ id: (lead[1] ?? '').toUpperCase(), words: [line.slice(lead[0].length)] })
  }
  const open = openIn(items, project)

  return parts.flatMap(({ id, words }): Typed[] => {
    const item = open.find(one => one.id === id)
    const text = words.join('\n').trim()
    if (item === undefined || text === '') return []
    const option = optionOf(item, /^(\d{1,3})\.?[ \t]*(?:\n|$)/.exec(text))

    return [{ item, said: option === undefined ? { kind: 'reply', text } : { kind: 'option', option } }]
  })
}

/**
 * What became of one: it is in the ledger; it was reworded, and they may have
 * read it as it was; the ledger did not take it, since it was settled or
 * reworded just then; or writing it failed.
 */
export type Taken = 'recorded' | 'reworded' | 'refused' | 'failed'

/** The number that their own words begin with, as one of an option may be meant; nothing of `2.5 seconds` or `1-2 days`. */
const FIRST_NUMBER = /^(\d{1,3})\b(?![.,:-]?\d)/

/** Whether an answer may go by a number, as `option 2` and `1,2` do, so that it says nothing without the options that the person saw. */
export const isByNumber = (said: SentAnswer): boolean => said.kind === 'option' || /\d/.test(said.text)

/**
 * What Claude is told of answers the person typed by a number, which it could
 * read otherwise than they did, and of those that were not recorded; null where
 * there is nothing to say. Of their own words that begin with a number it is
 * told what the number stands for, and judges itself whether they meant that.
 * What they sent while it worked, they wrote before they read what it ends its
 * turn with, though it reads it after that.
 */
export const typedNote = (typed: readonly (Typed & { taken: Taken })[], wasWorking = false): string | null => {
  const lines = typed.flatMap(({ item, said, taken }) => {
    if (taken === 'reworded') {
      const options = item.options.map((option, at) => `${at + 1} is ${JSON.stringify(option)}`).join(', ')
      const now = options === '' ? 'It has no options now.' : `Its options now: ${options}.`
      const whose = isRaisedElsewhere(item)
        ? 'Another agent raised it: have them type /ledger decisions and answer from that.'
        : wasWorking
          ? 'They wrote it while you worked, and may not have read what you wrote in that turn. Ask them again, unless you showed them these before that turn.'
          : 'If you showed them these since, take their answer as one to these, and settle it. If not, ask them again.'

      return [`${item.id}: it was reworded, and they may have read it as it was before, so their answer is not recorded. ${now} ${whose}`]
    }
    if (taken === 'refused') {
      return [`${item.id}: their answer is not recorded, since it was settled or reworded just now. Look at it with query_ledger, and ask them again if it is open.`]
    }
    if (taken === 'failed') return [`${item.id}: their answer could not be recorded. What they answered: ${JSON.stringify(said.kind === 'option' ? said.option : said.text)}.`]
    if (said.kind !== 'option') {
      const meant = optionOf(item, FIRST_NUMBER.exec(said.text))

      return meant === undefined ? [] : [`${item.id}: their words begin with a number, and the option of that number is ${JSON.stringify(meant)}.`]
    }
    const whose = isRaisedElsewhere(item) ? ' Another agent raised it and gets the answer: leave it open.' : ''

    return [`${item.id} ${JSON.stringify(item.title)}: they chose ${JSON.stringify(said.option)}.${whose}`]
  })

  return lines.length === 0 ? null : ['From the ledger, on the answers in this message:', ...lines].join('\n')
}
