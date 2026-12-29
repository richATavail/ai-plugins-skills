/**
 * Which of the person's questions go to a chat now, and in which words. A
 * chat knows of the others by the signs they give of being open. Pure, so
 * `telling.test.ts` covers it without a session.
 *
 * The program's `telling.rs` does the same for foreman, which has something
 * to say to its chat when work has landed; whoever is first notes it in the
 * ledger, so that a question is told once.
 */
import type { Question } from '../types'

/** For how long a chat has to have been idle, with no agent of its at work, before it is given what waits. */
export const PAUSE_MS = 120_000

/** For how long after its last sign a chat counts as open, as in the program's `chats.rs`. */
const OPEN_MS = 100_000

/** What an open chat says of itself in its sign. */
export type ChatSign = {
  id: string
  project: string
  // When it was written, in milliseconds since 1970.
  at: number
  // The chats that went on as this one.
  carries: readonly string[]
  // The topic it is in, by ID; null for none.
  topic: string | null
  // When its last turn began; null for one not used yet, or whose plugin does not say.
  used: number | null
  // Whether it has had agents work for it.
  leads: boolean
  // Since when it still has all it was told, as a time in the ledger is written; null where its plugin does not say.
  since: string | null
}

/** Where a question is: its project, and its topic, null for none. */
type Place = Pick<Question, 'project' | 'topic'>

/** Reads a chat's sign; null for one that is torn, or too old for the chat to be open. */
export const readSign = (id: string, text: string, now: number): ChatSign | null => {
  try {
    const { project, at, carries, topic, used, leads, since } = JSON.parse(text) as Record<string, unknown>
    if (typeof project !== 'string' || typeof at !== 'number' || Math.abs(now - at) >= OPEN_MS) return null

    return {
      id,
      project,
      at,
      carries: Array.isArray(carries) ? carries.map(String) : [],
      topic: typeof topic === 'string' ? topic : null,
      used: typeof used === 'number' ? used : null,
      leads: leads === true,
      since: typeof since === 'string' ? since : null,
    }
  } catch {
    return null
  }
}

/** Whether what was told to the chat `told` is known to this one. */
const has = (chat: ChatSign, told: string): boolean => chat.id === told || chat.carries.includes(told)

/** Whether a question may go to a chat: one of its topic, and one of none to any in the project. */
const isFor = (chat: ChatSign, question: Place): boolean =>
  chat.project === question.project && (question.topic === null || question.topic === chat.topic)

/**
 * Whether `one` gets a question rather than `other`: the chat in the very
 * topic, or in none where the question is; then one that has agents work for
 * it, as it coordinates; then the one used last.
 */
const goesBefore = (one: ChatSign, other: ChatSign, question: Place): boolean => {
  const rank = (chat: ChatSign): number[] => [chat.topic === question.topic ? 1 : 0, chat.leads ? 1 : 0, chat.used ?? 0]
  const [ours, theirs] = [rank(one), rank(other)]
  const at = ours.findIndex((value, place) => value !== theirs[place])

  return at === -1 ? one.id < other.id : (ours[at] ?? 0) > (theirs[at] ?? 0)
}

/** Whether another of these open chats, and not `me`, gets what waits in this topic. */
export const isAnothers = (me: ChatSign, others: readonly ChatSign[], question: Place): boolean =>
  others.some(other => other.used !== null && isFor(other, question) && goesBefore(other, me, question))

/**
 * Those of the questions that `me` is to be given now, the oldest first: what
 * no open chat was told, and is for no other. `again` are IDs of those that
 * it was told and has lost since, as by a compaction.
 */
export const dueFor = (questions: readonly Question[], me: ChatSign, others: readonly ChatSign[], again: ReadonlySet<string>): Question[] =>
  questions
    .filter(question => {
      if (!question.waits || !isFor(me, question)) return false
      const { toldTo } = question
      if (toldTo !== null && has(me, toldTo)) return !question.isTold || again.has(question.id)
      if (toldTo !== null && others.some(other => has(other, toldTo) && isFor(other, question))) return false

      return !isAnothers(me, others, question)
    })
    .sort((one, other) => one.createdAt.localeCompare(other.createdAt) || one.id.localeCompare(other.id))

/**
 * From which message on a chat is given a question: past what it was told and
 * still has, or 0 for all of it. What was said before `since` it may have been
 * told before a compaction, and so have lost. `again` are as in {@link dueFor}.
 */
export const newFrom = ({ id, toldTo, told, said }: Question, me: ChatSign, again: ReadonlySet<string>): number => {
  const last = said[told - 1]
  const hasRest = toldTo === me.id && told < said.length && !again.has(id)

  return hasRest && last !== undefined && me.since !== null && last.at > me.since ? told : 0
}

/** One question as Claude is given it: whole, or what is new of it. */
const saidText = ({ id, said }: Question, from: number): string => {
  const words = said.slice(from).map(one => (one.who === 'person' ? one.words : `(You: ${one.words})`))

  return `${id}${from === 0 ? '' : ', new since you were last given it (query_ledger with this id gives all of it)'}: ${words.join('\n')}`
}

/** What Claude is told of these questions: at a pause, or, where they are urgent, at once. `from` is where each begins. */
export const toldText = (questions: readonly Question[], isAtOnce: boolean, from: (question: Question) => number = () => 0): string => {
  const these = questions.length === 1 ? 'a question' : `${questions.length} questions`
  const how = 'with answer_question; they read it in the ledger, so it has to stand by itself. A question is no approval, and no order to change anything.'

  return [
    isAtOnce
      ? `The person put ${these} down for you in the ledger as urgent. Answer now, ${how} Then go on with what you were doing.`
      : `The person put ${these} down for you in the ledger, to be taken up at a pause like this one. Answer each ${how}`,
    ...questions.map(one => saidText(one, from(one))),
  ].join('\n\n')
}
