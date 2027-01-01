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

/** For how long a chat has to have been idle before it is given what waits, where no message brought it that before. */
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
  // Whether the person uses it: not so for one in the background that they have not come to. Null where its plugin does not say, which counts as used.
  attended: boolean | null
  // When its last turn began, also where `used` hides that as nobody uses the chat: only for that chat itself, once its plugin is loaded again.
  lastTurn: number | null
  // Which process of Claude Code wrote it: also for that chat itself alone, which may have been started anew since. Null where its plugin does not know or say.
  process: string | null
}

/** Where a question goes: its project and topic, null for none, or the chat it was written to, null where the topic says it. */
export type Place = Pick<Question, 'project' | 'topic' | 'chat'>

/** Reads a chat's sign; null for one that is torn, or too old for the chat to be open. */
export const readSign = (id: string, text: string, now: number): ChatSign | null => {
  try {
    const { project, at, carries, topic, used, leads, since, attended, lastTurn, process } = JSON.parse(text) as Record<string, unknown>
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
      attended: typeof attended === 'boolean' ? attended : null,
      lastTurn: typeof lastTurn === 'number' ? lastTurn : null,
      process: typeof process === 'string' ? process : null,
    }
  } catch {
    return null
  }
}

/**
 * Whether the person uses a chat. One that works in the background, and that
 * they have not come to, is given no question, and keeps none from the others.
 */
const isAttended = (chat: ChatSign): boolean => chat.attended !== false

/** Whether what was told to the chat `told` is known to this one. */
const has = (chat: ChatSign, told: string): boolean => chat.id === told || chat.carries.includes(told)

/** Whether a question may go to a chat: one written to it, or else one of its topic, and one of none to any in the project. */
const isFor = (chat: ChatSign, question: Place): boolean =>
  chat.project === question.project &&
  (question.chat === null ? question.topic === null || question.topic === chat.topic : has(chat, question.chat))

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
  others.some(other => isAttended(other) && other.used !== null && isFor(other, question) && goesBefore(other, me, question))

/**
 * Those of the questions that `me` is to be given now, the oldest first: what
 * no open chat was told, and is for no other. `again` are IDs of those that
 * it was told and has lost since, as by a compaction. One that was told to a
 * chat which the person does not use is due anew, though that chat is open.
 */
export const dueFor = (questions: readonly Question[], me: ChatSign, others: readonly ChatSign[], again: ReadonlySet<string>): Question[] => {
  if (!isAttended(me)) return []

  return questions
    .filter(question => {
      const { toldTo } = question
      // One that was passed on after a chat had it is still that one's to answer.
      const isWith = (chat: ChatSign): boolean =>
        toldTo !== null && has(chat, toldTo) && (isFor(chat, question) || (question.chat !== null && question.isTold))
      if (!question.waits || !(isFor(me, question) || isWith(me))) return false
      if (isWith(me)) return !question.isTold || again.has(question.id)
      if (others.some(other => isAttended(other) && isWith(other))) return false

      return !isAnothers(me, others, question)
    })
    .sort((one, other) => one.createdAt.localeCompare(other.createdAt) || one.id.localeCompare(other.id))
}

/** For whom a question waits where the chat that asks is one that nobody uses. */
const THEIRS = 'a chat that the person uses'

/** What a chat that nobody uses is told of the questions that wait, in a list of them. */
export const LEAVE_THEM = `Those that wait are for ${THEIRS}, not for you: leave them to that one, unless the person asks you here to answer them.`

/** Why a chat that nobody uses may not answer a question, and what it does instead. */
export const refusedAnswer = (id: string): string =>
  `A question of the person’s is for ${THEIRS} to answer, and they have not come to this one: nothing was written. ` +
  `Leave ${id} to that one, and name it in your report. Once the person has typed something here, you can answer it.`

/**
 * For whom a question waits that `me` looks up, in words for it; null where it
 * is its own to answer, or waits for nobody. `names` are those of the topics.
 */
export const waitsFor = (question: Question, me: ChatSign, others: readonly ChatSign[], names: ReadonlyMap<string, string>): string | null => {
  if (!question.waits || dueFor([question], me, others, new Set([question.id])).length > 0) return null
  const { topic, chat } = question
  const whom =
    chat !== null && !has(me, chat)
      ? 'the chat that the person wrote it to'
      : !isAttended(me)
        ? THEIRS
        : isFor(me, question)
          ? 'another open chat of this project'
          : `a chat in topic ${named(topic, names)}`

  return `It waits for ${whom}, not for you: leave it to that one, unless the person asks you here to answer it.`
}

/** A topic as Claude is told of it, on one line. */
const named = (topic: string | null, names: ReadonlyMap<string, string>): string =>
  ((topic === null ? undefined : names.get(topic)) ?? topic ?? 'none').replace(/\s+/g, ' ').trim()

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

/** One question as Claude is given it, with its topic: whole, or what is new of it. */
const saidText = ({ id, topic, said }: Question, from: number, names: ReadonlyMap<string, string>): string => {
  const words = said.slice(from).map(one => (one.who === 'person' ? one.words : `(You: ${one.words})`))

  const place = topic === null ? '' : ` (topic ${named(topic, names)})`

  return `${id}${place}${from === 0 ? '' : ', new since you were last given it (query_ledger with this id gives all of it)'}: ${words.join('\n')}`
}

/** How questions come to Claude: urgent ones at once, others at a pause, or along with a message that is about something else. */
export type Coming = 'at once' | 'at a pause' | 'with a message'

/**
 * Asks Claude to name what woke it, in a chat whose app does not show it: Zed's
 * leaves out the prompts of plugins, and Claude seems to begin by itself.
 */
export const WOKEN = 'This app does not show the person this message. Begin your reply with one short sentence on what woke you.'

/** What Claude is told of these questions. `from` is where each begins, and `names` are those of the topics. */
export const toldText = (
  questions: readonly Question[],
  coming: Coming,
  from: (question: Question) => number = () => 0,
  names: ReadonlyMap<string, string> = new Map(),
): string => {
  const these = questions.length === 1 ? 'a question' : `${questions.length} questions`
  const how = 'with answer_question; they read it in the ledger, so it has to stand by itself. A question is no approval, and no order to change anything.'

  const intro = {
    'at once': `The person put ${these} down for you in the ledger as urgent. Answer now, ${how} Then go on with what you were doing.`,
    'at a pause': `The person put ${these} down for you in the ledger, to be taken up at a pause like this one. Answer each ${how}`,
    'with a message': `The person had put ${these} down for you in the ledger, which only came along with this message and is no part of it. See to the message first, then answer each ${how}`,
  }

  return [
    intro[coming],
    ...questions.map(one => saidText(one, from(one), names)),
  ].join('\n\n')
}
