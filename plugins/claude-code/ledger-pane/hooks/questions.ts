/**
 * The questions the person puts down for the agent: how one stands, what
 * Claude is shown of it, and what the `answer_question` tool takes. Pure, so
 * `questions.test.ts` covers it without a session.
 */
import type { Question } from '../types'
import { clip, dayLabel, projectName } from './model.ts'
import type { QuestionReply } from './store.ts'
import { isPlainId } from './tickets.ts'

/** Whether the agent asked back, and the person has not written since. */
export const isAskingBack = (question: Question): boolean => question.said.at(-1)?.isAsking === true

/** The last message, where the person can still change it: it is theirs, and no agent was given it. Null where they cannot. */
export const changeable = ({ closedAt, waits, said, told }: Question): string | null => {
  const last = said.at(-1)

  return closedAt === null && waits && said.length > told && last?.who === 'person' ? last.words : null
}

/** How a question stands, in a word or two. */
export const questionState = (question: Question): string => {
  if (question.closedAt !== null) return 'closed'
  if (question.waits) return question.isUrgent ? 'waits, urgent' : 'waits'
  if (isAskingBack(question)) return 'asked back'

  return question.bead === null || question.said.at(-1)?.who === 'agent' ? 'answered' : 'became a bead'
}

const DAY_SECONDS = 86_400

/** How a question stands for the person, with its sign, as the terminal view has it. */
const standing = (question: Question): readonly [sign: string, words: string] => {
  if (question.closedAt !== null) return ['✓', 'closed']
  if (question.waits) return question.isUrgent ? ['!', 'urgent'] : ['?', 'waits']
  if (isAskingBack(question)) return ['?', 'asks you']

  return ['✓', question.bead !== null && question.said.at(-1)?.who !== 'agent' ? 'a bead' : 'answered']
}

/**
 * How many seconds a question has been as it is: since the first of the
 * person's words after the agent's last while it waits, else since the last
 * that was said.
 */
export const secondsSince = (question: Question, now: number): number => {
  const answered = question.said.findLastIndex(one => one.who === 'agent')
  const first = question.waits ? question.said[answered + 1] : undefined
  const at = (first ?? question.said.at(-1))?.at ?? question.createdAt

  return Math.max(0, Math.floor((now - Date.parse(at)) / 1000))
}

/** So many seconds in the largest unit that fits: `now`, `5 min`, `2 h`, `3 days`. */
export const ageLabel = (seconds: number): string => {
  if (seconds < 60) return 'now'
  if (seconds < 3600) return `${Math.floor(seconds / 60)} min`
  if (seconds < DAY_SECONDS) return `${Math.floor(seconds / 3600)} h`
  const days = Math.floor(seconds / DAY_SECONDS)

  return days === 1 ? '1 day' : `${days} days`
}

/** Whether a question has waited for more than a day, which the person is told. */
export const isLate = (question: Question, now: number): boolean => question.waits && secondsSince(question, now) > DAY_SECONDS

/** What a question became, with how its bead stands where the ledger knows: `ps-c1x, open · plan P-2 D`. */
const becameNow = (question: Question, beadStatus: string): string[] => [
  ...(question.bead === null ? [] : [beadStatus === '' ? question.bead : `${question.bead}, ${beadStatus}`]),
  ...(question.planRow === null ? [] : [`plan ${question.planRow}`]),
]

/** A question's row in the pane: its sign and ID, its words, how it stands, what it became and since when. */
export const questionRow = (question: Question, beadStatus: string, now: number): string => {
  const [sign, words] = standing(question)
  const notes = [
    ...(question.isNew && question.closedAt === null ? ['new'] : []),
    words,
    ...becameNow(question, beadStatus),
    ...(question.closedAt === null ? [ageLabel(secondsSince(question, now))] : []),
  ]

  return `${sign} ${question.id} ${(question.said[0]?.words ?? '').replace(/\s+/g, ' ').trim()}  [${notes.join(' · ')}]`
}

/** All that was said on a question, for the person, and who gets what waits. */
export const questionDetail = (question: Question, beadStatus: string, gets: string): string => {
  const became = becameNow(question, beadStatus)
  const [first, ...more] = question.said

  return [
    first?.words ?? '',
    ...more.map(one => `${one.who === 'person' ? 'You' : one.isAsking ? 'The agent asks' : 'The agent'}, ${dayLabel(one.at)}:\n${one.words}`),
    [
      ...(question.waits ? [question.isHeld ? 'You are editing your last message: it goes out after that.' : gets] : []),
      ...(became.length === 0 ? [] : [`Became ${became.join(' · ')}`]),
      `Put down in ${projectName(question.project)}, ${dayLabel(question.createdAt)}`,
    ].join('\n'),
  ].join('\n\n')
}

/**
 * Who gets a question, and when, as far as this chat can tell: it knows of
 * itself, and that it is there. `isForOne` says that it was written to one chat.
 */
export const whoGets = (isHere: boolean, topic: string | null, isUrgent: boolean, isForOne = false): string => {
  const when = isUrgent ? 'at once' : 'with its next message or once it is idle for 2 minutes'
  if (isHere) return `This chat gets it, ${when}.`
  if (isForOne) return `The chat you wrote it to gets it, ${when}, or once that is open again. One that works in the background gets it once you have typed there.`

  return topic === null
    ? `A chat of this project gets it, ${when}, or the next one if none is open.`
    : `A chat in topic ${topic} gets it, ${when}, or the next one there if none is open.`
}

/** What the person typed as a new question: one that begins with an exclamation mark is urgent. Null when it says nothing. */
export const typedQuestion = (text: string): { words: string; isUrgent: boolean } | null => {
  const isUrgent = text.trimStart().startsWith('!')
  const words = (isUrgent ? text.trimStart().slice(1) : text).trim()

  return words === '' ? null : { words, isUrgent }
}

/** The longest title of a bead made of a question. */
const TITLE_WIDTH = 200

/** The bead a question becomes: the question on one line, and all that was said on it. */
export const beadOf = (question: Question): { title: string; description: string } => ({
  title: clip((question.said[0]?.words ?? '').replace(/\s+/g, ' ').trim(), TITLE_WIDTH),
  description: [
    ...question.said.map(one => (one.who === 'person' ? one.words : `The agent: ${one.words}`)),
    `Asked in the session ledger as ${question.id}.`,
  ].join('\n\n'),
})

/** What a question became, for a line; empty while it is nothing but a question. */
const became = (question: Question): string =>
  [question.bead, question.planRow === null ? null : `plan ${question.planRow}`].filter(one => one !== null).join(', ')

/** How much of a question a line in a list carries; by its ID it is given whole. */
const LINE_WIDTH = 160

/** What an agent that asks is shown of a message that the person is changing. */
const REWRITTEN = '(The person is rewriting this message: you are given it when they are done.)'

/** A question's line in a list. */
export const questionLine = (question: Question): string => {
  const isRewritten = question.isHeld && question.said.length === 1
  const text = isRewritten ? REWRITTEN : (question.said[0]?.words ?? '').replace(/\s+/g, ' ').trim()
  const now = became(question)

  return `${question.id}  question  ${questionState(question)}  ${clip(text, LINE_WIDTH)}${now === '' ? '' : ` (${now})`}`
}

/**
 * All that was said on a question, each with who said it and when, for an
 * agent. `whose` says for whom it waits, where that is not this agent.
 */
export const questionText = (question: Question, whose: string | null = null): string => {
  const now = became(question)
  const last = question.said.length - 1
  const words = (one: Question['said'][number], at: number): string => (question.isHeld && at === last ? REWRITTEN : one.words)

  return [
    `${question.id}  question  ${questionState(question)}`,
    ...question.said.map(
      (one, at) => `${one.who === 'person' ? 'The person' : one.isAsking ? 'Asked back' : 'Answered'}, ${dayLabel(one.at)}: ${words(one, at)}`,
    ),
    ...(now === '' ? [] : [`Became ${now}`]),
    ...(question.waits && (!question.isHeld || question.told > 0) ? [whose ?? `It waits for you: answer it with answer_question, id ${question.id}.`] : []),
  ].join('\n')
}

/** A call of the `answer_question` tool, checked. */
export type AnswerRequest = {
  id: string
  // What to say, and whether it asks back; null where only a bead is named.
  said: { words: string; isAsking: boolean } | null
  // The bead that was made of it at the person's wish.
  bead: string | null
}

/** The `answer_question` tool's input schema, as the model reads it. */
export const ANSWER_SCHEMA = {
  type: 'object',
  properties: {
    id: { type: 'string', description: 'the question, Q-XXXX' },
    answer: { type: 'string', description: 'your answer, in words for the person: they read it in the ledger, apart from this chat. A file or a page may be a link, [the design](docs/a.md:40): they see the words, and a click opens it' },
    ask_back: { type: 'string', description: 'in place of answer: what you need to know from the person before you can answer' },
    bead: { type: 'string', description: 'the ID of the bead that you made of the question because the person asked you to; alone, or with an answer' },
  },
  required: ['id'],
} as const

/** Checks the tool's input, which the model wrote: what to do, or the sentence to refuse it with. */
export const answerRequest = (input: Readonly<Record<string, unknown>>): AnswerRequest | { refusal: string } => {
  const id = typeof input.id === 'string' ? input.id.trim().toUpperCase() : ''
  if (!/^Q-[0-9A-Z]{4}$/.test(id)) return { refusal: 'id must be a question’s, such as Q-7KQ2.' }
  const text = (name: string): string | null | undefined => {
    const given = input[name] ?? ''
    return typeof given === 'string' ? given.trim() || null : undefined
  }
  const [answer, askBack, bead] = [text('answer'), text('ask_back'), text('bead')]
  if (answer === undefined || askBack === undefined || bead === undefined) return { refusal: 'answer, ask_back and bead must be text.' }
  if (answer !== null && askBack !== null) return { refusal: 'Give answer or ask_back, not both.' }
  if (bead !== null && !isPlainId(bead)) return { refusal: 'bead must be a bead’s ID.' }
  const words = answer ?? askBack
  if (words === null && bead === null) {
    return { refusal: 'Give an answer, or ask_back. A question cannot be closed from here: only the person closes one.' }
  }

  return { id, said: words === null ? null : { words, isAsking: askBack !== null }, bead }
}

/** What Claude is told of its answer; for what the person wrote meanwhile, that it still waits. */
export const replyWords = (id: string, reply: QuestionReply, isAsking: boolean): { result: string } | { deny: string } => {
  switch (reply.kind) {
    case 'missing':
      return { deny: `There is no question ${id} in this project.` }
    case 'closed':
      return { deny: `The person has closed ${id}: nothing was written, and it needs no answer.` }
    case 'taken':
      return { result: `${isAsking ? 'Asked back on' : 'Answered'} ${id}. The person sees it in the ledger, and closes it.` }
    case 'more':
      return {
        result: [`Your words are on ${id}, but the person had written more meanwhile, which still waits for you:`, ...reply.words].join('\n\n'),
      }
  }
}
