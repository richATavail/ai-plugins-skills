/**
 * Reading what the session did into ledger items: which `bd` commands a
 * shell command ran and the bead IDs their output names, what `bd show`
 * said of each bead, and which of the question dialog's questions the
 * person answered. Pure: the hooks in `register.tsx` run the commands and
 * hand the text here.
 *
 * The `bd` formats are those of `bd` 1.2.2; `capture.test.ts` holds
 * recordings of each.
 */
import type { BeadState } from './store'

/** The `bd` subcommands that create or change a bead. */
export type BdChange = 'create' | 'q' | 'update' | 'close' | 'reopen'

/**
 * A `bd` invocation of one of the changing subcommands, after any global
 * flags (`bd --json close …`), at the start of the command or after a
 * separator, so `echo bd close` does not count.
 */
const BD_CHANGE = /(?:^|[;&|(\n])\s*bd\s+(?:--?[\w-]+(?:=\S+)?\s+)*(create|q|update|close|reopen)\b/g

/** Every changing `bd` subcommand a shell command runs, in order; empty for none. */
export const bdChanges = (command: string): BdChange[] =>
  [...command.matchAll(BD_CHANGE)].map(match => match[1] as BdChange)

/** Escapes text for use inside a regular expression. */
const escape = (text: string): string => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

/**
 * A bead ID of the project's prefix: the prefix, a hyphen, a base36 hash,
 * and for a child bead one or more `.n` suffixes (`ws-weet.13`).
 */
const beadId = (prefix: string): string => `${escape(prefix)}-[a-z0-9]+(?:\\.\\d+)*`

/**
 * The beads a `bd create` or `bd q` printed as new, in whichever of its
 * three forms: `✓ Created issue: <id> — <title>` by default, the bare ID
 * alone on a line under `--silent` and from `bd q`, or the `id` field of
 * the object `--json` prints. The bare form is recognized only by the
 * project's prefix, so a line that merely looks like an ID is not taken.
 */
export const createdIds = (stdout: string, prefix: string): string[] => {
  const found = new Set<string>()
  for (const match of stdout.matchAll(/Created issue: (\S+)/g)) found.add(match[1] ?? '')
  const bare = new RegExp(`^${beadId(prefix)}$`)
  for (const line of stdout.split('\n')) if (bare.test(line.trim())) found.add(line.trim())
  const created = jsonId(stdout)
  if (created !== undefined) found.add(created)
  found.delete('')

  return [...found]
}

/** The top-level `id` of the object `bd create --json` prints, if that is what `stdout` is. */
function jsonId(stdout: string): string | undefined {
  const text = stdout.trim()
  if (!text.startsWith('{')) return undefined
  try {
    const parsed: unknown = JSON.parse(text)
    const id = (parsed as { id?: unknown }).id
    return typeof id === 'string' ? id : undefined
  } catch {
    // Not the --json form: the other forms have been read already.
    return undefined
  }
}

/**
 * Every ID of the project's prefix the output names, in order and once
 * each. Update, close and reopen print the IDs they changed
 * (`✓ Updated issue: <id>`, `✓ Closed <id>`, `↻ Reopened <id>`); `bd`
 * resolves a prefix typed in the command to the full ID it prints, which
 * is why IDs are read from here and never from the command.
 */
export const mentionedIds = (stdout: string, prefix: string): string[] => {
  const pattern = new RegExp(`(?<![\\w.-])${beadId(prefix)}(?![\\w-])`, 'g')

  return [...new Set([...stdout.matchAll(pattern)].map(match => match[0]))]
}

/**
 * What `bd show --json <ids…>` said: an array of the beads it found, the
 * ones it did not left out; when it found none it prints an error object
 * saying so, read here as no beads. Anything else (no `bd`, no database,
 * another error) is `null`: `bd` did not answer, which must not be taken
 * for every bead being gone.
 */
export const shownBeads = (stdout: string): BeadState[] | null => {
  let parsed: unknown
  try {
    parsed = JSON.parse(stdout)
  } catch {
    return null
  }
  if (!Array.isArray(parsed)) {
    const error = (parsed as { error?: unknown } | null)?.error
    return typeof error === 'string' && error.startsWith('no issues found') ? [] : null
  }

  return parsed.flatMap((one: unknown) => {
    const { id, title, status } = one as { id?: unknown; title?: unknown; status?: unknown }
    return typeof id === 'string' && typeof title === 'string' && typeof status === 'string' ? [{ id, title, status }] : []
  })
}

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
  questions: readonly { question: string; options?: readonly { label: string }[] }[],
  answers: Readonly<Record<string, unknown>> | undefined,
): AskedQuestion[] =>
  questions.map(one => {
    const answer = answers?.[one.question]
    return {
      title: one.question,
      options: (one.options ?? []).map(option => option.label),
      answer: typeof answer === 'string' && answer.trim() !== '' ? answer : null,
    }
  })
