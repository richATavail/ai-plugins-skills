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
  // What they wrote where they did not answer it, which settles nothing by itself; null when nothing.
  said: string | null
}

/**
 * The questions of one AskUserQuestion call and what the person answered.
 * The dialog's `answers` maps each question's text to its answer, a
 * multi-select's options joined by commas; a question left out of it was
 * not answered. A dialog that was refused or dismissed answered nothing.
 *
 * A note is what they typed beside one question, and goes with that one. With an
 * answer it may be the condition on which that holds, so it is kept in it.
 *
 * `response` is what they wrote in place of picking. It is on the whole dialog
 * and may ask something back, so it goes with each question left unanswered and
 * answers none. Where none was, it goes with each answer, so as not to be lost.
 * Where the topic question was put and not answered, they may be about that one,
 * and nobody can know: they go with none.
 *
 * Where the dialog ran out of time, neither was sent, so neither is read.
 */
export const askedQuestions = (
  questions: readonly { question: string; header?: string; options?: readonly { label: string }[] }[],
  dialog: DialogResult | undefined,
): AskedQuestion[] => {
  const answerTo = (one: { question: string }): string | null => wordsOf(dialog?.answers?.[one.question])
  const isSent = dialog?.afkTimeoutMs === undefined
  const isTopicOpen = questions.some(one => isTopicQuestion(one) && answerTo(one) === null)
  const written = isSent && !isTopicOpen ? trimmed(dialog?.response) : null
  const isAllAnswered = questions.every(one => answerTo(one) !== null)

  return questions.filter(one => !isTopicQuestion(one)).map(one => {
    const answer = answerTo(one)
    const note = isSent ? trimmed(noteIn(dialog?.annotations?.[one.question])) : null
    const words = [note, answer === null || isAllAnswered ? written : null].filter(said => said !== null)

    return {
      title: one.question,
      options: (one.options ?? []).map(option => option.label),
      answer: answer === null ? null : [answer, ...words.map(said => `(also wrote: ${said})`)].join(' '),
      said: answer === null && words.length > 0 ? words.join('\n') : null,
    }
  })
}

/** What a field of the dialog's result says, as it stands there; null where it says nothing. */
const wordsOf = (value: unknown): string | null => (typeof value === 'string' && value.trim() !== '' ? value : null)

/** The same without the space around it, for what the person typed. */
const trimmed = (value: unknown): string | null => wordsOf(value)?.trim() ?? null

/** The note in what the dialog's result holds on one question, whatever its shape, which the tool's types leave open. */
const noteIn = (annotation: unknown): unknown => (annotation as { notes?: unknown } | null | undefined)?.notes

/** What came of a dialog, as far as the plugin reads it. */
export type DialogResult = {
  answers?: Readonly<Record<string, unknown>>
  // What the person wrote in place of picking an option.
  response?: string
  // By a question's text, what they typed beside it, as `notes`.
  annotations?: Readonly<Record<string, unknown>>
  // Whether they asked for other questions instead.
  followUp?: boolean
  // Set where it ran out of time.
  afkTimeoutMs?: number
}

/** What Claude Code's refusal of a call begins with that does not fit the tool's input. */
const MALFORMED = 'InputValidationError'

/**
 * Whether Claude Code refused a question call as malformed. It checks that
 * before it shows a dialog, so the person never saw the question. One that they
 * left with Esc, or that a program declined for them, is an error as well, with
 * other words. Nothing but the words tells them apart.
 */
export const isMalformed = (outcome: { isError?: boolean | undefined; result?: unknown; deny?: string | undefined }): boolean =>
  outcome.isError === true && typeof outcome.result === 'string' && outcome.result.startsWith(MALFORMED)

/**
 * Whether the person answered a dialog, in whichever way, and so was there: not
 * where it was refused, left without an answer, or ran out of time, whatever
 * that picked.
 */
export const isAnswered = (result: DialogResult | undefined): boolean =>
  result !== undefined &&
  result.afkTimeoutMs === undefined &&
  (result.followUp === true ||
    [result.response, ...Object.values(result.answers ?? {}), ...Object.values(result.annotations ?? {}).map(noteIn)].some(said => wordsOf(said) !== null))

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
