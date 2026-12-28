/**
 * `bd` (beads), the one tracker the plugin reads by itself, with nothing
 * configured: which of its commands a shell command ran, the bead IDs their
 * output names, what `bd list` and `bd show` say of a bead, and the
 * bead made of a decision or a question. Everything the ledger knows of `bd` is here,
 * behind {@link Tracker}; the rest of the plugin names `bd` only through
 * {@link BEADS}.
 *
 * The output formats are those of `bd` 1.3.1, which prints every one of
 * them as 1.2.2 did; `beads.test.ts` holds recordings of each.
 */
import type { CommandResult, CommandRunner, IssueState, Tracker } from '../types'
import { runFailure } from './commands.ts'

/** The `bd` subcommands that create or change a bead. */
type BdChange = 'create' | 'q' | 'update' | 'close' | 'reopen'

/**
 * A `bd` invocation of one of the changing subcommands, after any global
 * flags (`bd --json close …`), at the start of the command or after a
 * separator, so `echo bd close` does not count. An opening brace is one, as
 * in a function (`mk() { bd create …; }`), and the words of a loop or branch
 * may come between (`; do bd close …`). Variables may be set for it first
 * (`PATH="…:$PATH" bd create`), their values quoted in whole or part.
 *
 * On Windows it may be given its ending, `bd.exe`.
 *
 * Only the separator is consumed, so a `bd` inside a value
 * (`ID="$(bd q x)" bd update y`) is found as well as the one after it. A
 * line's end is itself a separator, so nothing before `bd` crosses one.
 *
 * It runs on every shell command, so no part may match one text in two ways:
 * a value holds no separator unquoted, and a flag's dashes are read as one.
 * Text that quotes such a command after a separator counts too, at little
 * cost, as IDs are read from what the command printed.
 */
const BD_CHANGE =
  /(?:^|[;&|(\n]|\{(?=\s))(?=[^\S\n]*(?:(?:do|then|else)[^\S\n]+)?(?:[A-Za-z_]\w*=(?:[^\s"';&|(){]|\{(?!\s)|"(?:[^"\\]|\\.)*"|'[^']*')*[^\S\n]+)*bd(?:\.exe)?\s+(?:-[\w-]+(?:=\S+)?\s+)*(create|q|update|close|reopen)\b)/g

/** Every changing `bd` subcommand a shell command runs, in order; empty for none. */
const bdChanges = (command: string): BdChange[] =>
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
const createdIds = (stdout: string, prefix: string): string[] => {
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
const mentionedIds = (stdout: string, prefix: string): string[] => {
  const pattern = new RegExp(`(?<![\\w.-])${beadId(prefix)}(?![\\w-])`, 'g')

  return [...new Set([...stdout.matchAll(pattern)].map(match => match[0]))]
}

/**
 * What `bd list --json` said: an array of the beads it found, the ones it
 * did not left out, and `[]` when it found none. Anything else (no `bd`, no
 * database, another error) is a failure: `bd` did not answer, which must
 * not be taken for every bead being gone.
 */
const listedBeads = (ran: CommandResult): { states: IssueState[] } | { failure: string } => {
  let parsed: unknown
  try {
    parsed = JSON.parse(ran.stdout)
  } catch {
    parsed = undefined
  }
  if (ran.exitCode !== 0 || !Array.isArray(parsed)) {
    return { failure: (ran.stderr.trim().split('\n')[0] ?? '') || `bd list exited ${ran.exitCode} without a list` }
  }

  return {
    states: parsed.flatMap((one: unknown) => {
      const { id, title, status } = one as { id?: unknown; title?: unknown; status?: unknown }
      return typeof id === 'string' && typeof title === 'string' && typeof status === 'string' ? [{ id, title, status }] : []
    }),
  }
}

/**
 * Asks for exactly the beads named, whatever their state: `--all` keeps
 * closed ones, `--include-ephemeral` the ephemeral ones `bd list` otherwise
 * hides, and `--limit 0` lifts the default limit of 50, which caps `--id`
 * too. One call costs about the same for 1 ID as for 60, where `bd show
 * --json` costs seconds per bead.
 */
const LIST_BY_ID = ['bd', 'list', '--json', '--all', '--include-ephemeral', '--limit', '0', '--id'] as const

/** What `bd` says of {@link LIST_BY_ID} when it is older than `--include-ephemeral`, as 1.2.2 is. */
const NO_EPHEMERAL = /unknown flag: --include-ephemeral/

/** What `bd` says when it has no bead of the ID it was asked for, unlike when it cannot tell. */
const NOT_FOUND = /no issues? found matching/

/**
 * What a `bd` without `--include-ephemeral` says of the beads named. It lists
 * no ephemeral bead, so those missing are asked for by name: a bead that `bd`
 * is taken not to have is marked gone.
 */
async function statesWithoutOption(run: CommandRunner, project: string, ids: readonly string[]) {
  const listed = listedBeads(await run([...LIST_BY_ID.filter(one => one !== '--include-ephemeral'), ids.join(',')], project))
  if ('failure' in listed) return listed
  const missing = ids.filter(id => !listed.states.some(state => state.id === id))
  if (missing.length === 0) return listed
  const ran = await run(['bd', 'show', ...missing, '--json'], project)
  // It says of each it could not show why, and ends well if it showed any.
  const troubles = ran.stderr.split('\n').filter(line => line.startsWith('Error'))
  const trouble = troubles.find(line => !NOT_FOUND.test(line))
  if (trouble !== undefined) return { failure: trouble.trim() }
  if (ran.exitCode !== 0 && troubles.length > 0) return listed
  const shown = listedBeads(ran)

  return 'failure' in shown ? shown : { states: [...listed.states, ...shown.states] }
}

/** `bd show` text: no color, whatever the terminal it thinks it has. */
const PLAIN = { NO_COLOR: '1' }

/** The `bd` tracker. */
export const BEADS: Tracker = {
  name: 'bd',

  effectOf(command: string) {
    const changes = bdChanges(command)
    return {
      isCreating: changes.includes('create') || changes.includes('q'),
      isChanging: changes.length > 0,
    }
  },

  isOpen(status: string) {
    return status !== 'closed'
  },

  async prefix(run: CommandRunner, project: string) {
    try {
      const ran = await run(['bd', 'config', 'get', 'issue_prefix'], project)
      const text = ran.stdout.trim()
      return ran.exitCode === 0 && /^[\w-]+$/.test(text) ? text : null
    } catch {
      // No bd here: the project has no prefix, and bare IDs are not read.
      return null
    }
  },

  createdIds(output: string, prefix: string | null) {
    return createdIds(output, prefix ?? '')
  },

  mentionedIds,

  async states(run: CommandRunner, project: string, ids: readonly string[]) {
    try {
      const ran = await run([...LIST_BY_ID, ids.join(',')], project)
      return NO_EPHEMERAL.test(ran.stderr) ? await statesWithoutOption(run, project, ids) : listedBeads(ran)
    } catch (error) {
      return { failure: runFailure('bd', error) }
    }
  },

  async detail(run: CommandRunner, project: string, id: string) {
    let ran
    try {
      ran = await run(['bd', 'show', id], project, PLAIN)
    } catch (error) {
      return { failure: runFailure('bd', error) }
    }
    return ran.exitCode === 0 && ran.stdout.trim() !== ''
      ? { text: ran.stdout, ...(ran.isStdoutTruncated === true ? { isCut: true } : {}) }
      : { failure: (ran.stderr.trim().split('\n')[0] ?? '') || `bd show exited ${ran.exitCode}` }
  },

  async create(run: CommandRunner, project: string, type: 'decision' | 'task', title: string, description: string) {
    let ran
    try {
      ran = await run(['bd', 'create', `--type=${type}`, `--title=${title}`, `--description=${description}`, '--silent'], project)
    } catch (error) {
      return { failure: runFailure('bd', error) }
    }
    const id = ran.stdout.trim()
    return ran.exitCode !== 0 || id === '' || /\s/.test(id)
      ? { failure: `bd create failed: ${(ran.stderr.trim() || id).slice(0, 200)}` }
      : { id }
  },
}
