/**
 * The questions the person puts down for the agent: how one stands, what
 * Claude is shown of it, and what the `answer_question` tool takes. Pure, so
 * `questions.test.ts` covers it without a session.
 */
import type { Question } from '../types'
import { clip, dayLabel } from './model.ts'
import type { QuestionReply } from './store.ts'
import { isPlainId } from './tickets.ts'

/** Whether the agent asked back, and the person has not written since. */
export const isAskingBack = (question: Question): boolean => question.said.at(-1)?.isAsking === true

/** How a question stands, in a word or two. */
export const questionState = (question: Question): string => {
  if (question.closedAt !== null) return 'closed'
  if (question.waits) return question.isUrgent ? 'waits, urgent' : 'waits'
  if (isAskingBack(question)) return 'asked back'

  return question.bead === null || question.said.at(-1)?.who === 'agent' ? 'answered' : 'became a bead'
}

/** What a question became, for a line; empty while it is nothing but a question. */
const became = (question: Question): string =>
  [question.bead, question.planRow === null ? null : `plan ${question.planRow}`].filter(one => one !== null).join(', ')

/** How much of a question a line in a list carries; by its ID it is given whole. */
const LINE_WIDTH = 160

/** A question's line in a list. */
export const questionLine = (question: Question): string => {
  const text = (question.said[0]?.words ?? '').replace(/\s+/g, ' ').trim()
  const now = became(question)

  return `${question.id}  question  ${questionState(question)}  ${clip(text, LINE_WIDTH)}${now === '' ? '' : ` (${now})`}`
}

/** All that was said on a question, each with who said it and when. */
export const questionText = (question: Question): string => {
  const now = became(question)

  return [
    `${question.id}  question  ${questionState(question)}`,
    ...question.said.map(one => `${one.who === 'person' ? 'The person' : one.isAsking ? 'Asked back' : 'Answered'}, ${dayLabel(one.at)}: ${one.words}`),
    ...(now === '' ? [] : [`Became ${now}`]),
    ...(question.waits ? [`It waits for you: answer it with answer_question, id ${question.id}.`] : []),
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
    answer: { type: 'string', description: 'your answer, in words for the person: they read it in the ledger, apart from this chat' },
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
