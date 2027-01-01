/**
 * Reading the question dialog into ledger items: which of its questions
 * the person answered, and what they answered to the topic question. Pure:
 * the hooks in `register.tsx` hand the dialog's input and result here.
 */
/** One question the dialog put, as the ledger records it. */
export type AskedQuestion = {
  title: string
  options: string[]
  // The person's answer; null when they left it unanswered.
  answer: string | null
}

/**
 * The questions of one AskUserQuestion call and what the person answered.
 * The dialog's `answers` maps each question's text to its answer, a
 * multi-select's options joined by commas; a question left out of it was
 * not answered. A dialog that was refused or dismissed answered nothing.
 */
export const askedQuestions = (
  questions: readonly { question: string; header?: string; options?: readonly { label: string }[] }[],
  answers: Readonly<Record<string, unknown>> | undefined,
): AskedQuestion[] =>
  questions
    .filter(one => !isTopicQuestion(one))
    .map(one => {
      const answer = answers?.[one.question]
      return {
        title: one.question,
        options: (one.options ?? []).map(option => option.label),
        answer: typeof answer === 'string' && answer.trim() !== '' ? answer : null,
      }
    })

/** What came of a dialog, as far as the plugin reads it. */
export type DialogResult = {
  answers?: Readonly<Record<string, unknown>>
  // What the person wrote in place of picking an option.
  response?: string
  // Whether they asked for other questions instead.
  followUp?: boolean
  // Set where it ran out of time.
  afkTimeoutMs?: number
}

/**
 * Whether the person answered a dialog, in whichever way, and so was there: not
 * where it was refused, left without an answer, or ran out of time, whatever
 * that picked.
 */
export const isAnswered = (result: DialogResult | undefined): boolean =>
  result !== undefined &&
  result.afkTimeoutMs === undefined &&
  (result.followUp === true || [result.response, ...Object.values(result.answers ?? {})].some(answer => typeof answer === 'string' && answer.trim() !== ''))

/**
 * The topic question's chip and wording. The plugin asks Claude to put it
 * in exactly these words, and recognizes it by them, so the answer is
 * acted on by the plugin and never recorded as a decision.
 */
export const TOPIC_HEADER = 'Topic'
export const TOPIC_QUESTION = 'Which ledger topic should this session belong to?'

/** The answers that leave the session in no topic: the person declined, or deferred to the pane. */
export const NO_TOPIC = 'No topic for now'
export const CHOOSE_LATER = "I'll choose in /ledger"

/** Whether a dialog question is the topic question. */
export const isTopicQuestion = (one: { question: string; header?: string }): boolean =>
  one.header === TOPIC_HEADER && one.question === TOPIC_QUESTION

/**
 * What the person answered to the topic question: a topic's name, picked
 * or typed into the dialog's "Other", or null for no topic. Null also for
 * a dialog dismissed, refused, or resolved by its idle timeout, which no
 * person answered. `undefined` when the call did not put the question.
 */
export const topicAnswer = (
  questions: readonly { question: string; header?: string }[],
  answers: Readonly<Record<string, unknown>> | undefined,
  isIdleTimeout: boolean,
): string | null | undefined => {
  if (!questions.some(isTopicQuestion)) return undefined
  const answer = answers?.[TOPIC_QUESTION]
  if (isIdleTimeout || typeof answer !== 'string') return null
  const name = answer.trim()

  return name === '' || name === NO_TOPIC || name === CHOOSE_LATER ? null : name
}
