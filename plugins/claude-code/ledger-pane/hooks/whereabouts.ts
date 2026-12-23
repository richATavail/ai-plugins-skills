/**
 * Where a session belongs, asked of command-line tools because the host does
 * not say: the project its root is in, and the session its conversation was
 * carried on from. Each answer that cannot be had is no answer rather than an
 * error, since a session must be recorded somewhere all the same.
 */
import type { CommandResult, CommandRunner } from '../types'

/** What running a command came to, or null when it could not be run. */
const ranOrNull = (run: CommandRunner, argv: readonly string[], cwd: string): Promise<CommandResult | null> =>
  run(argv, cwd).catch(() => null)

/** What a command printed, or null when it failed. */
const printed = async (run: CommandRunner, argv: readonly string[], cwd: string): Promise<string | null> => {
  const ran = await ranOrNull(run, argv, cwd)

  return ran?.exitCode === 0 ? ran.stdout : null
}

/** The git folder of a linked working tree, which is inside the main tree's. */
const LINKED_TREE = /^(.+)\/\.git\/worktrees\/[^/]+$/

/**
 * The repository `root` is in: its working tree's top, or the main tree's
 * when that one is linked to it, and its origin's address. Null outside one.
 * Both options asked for give whole paths in every version of git still met
 * with; one it does not know it prints back as if it were an answer, so only
 * a whole path is taken.
 */
export async function repositoryAt(run: CommandRunner, root: string): Promise<{ root: string; remote: string | null } | null> {
  const said = await printed(run, ['git', '-C', root, 'rev-parse', '--show-toplevel', '--absolute-git-dir'], root)
  const [tree = '', folder = ''] = said?.split('\n') ?? []
  if (!tree.startsWith('/')) return null
  const remote = (await printed(run, ['git', '-C', root, 'remote', 'get-url', '--push', 'origin'], root))?.trim()

  return { root: LINKED_TREE.exec(folder)?.[1] ?? tree, remote: remote || null }
}

/** The sessions one line of a transcript says it was forked from; those it only drew on are not its past. */
const forksIn = (line: string): string[] => {
  let found: unknown
  try {
    found = (JSON.parse(line) as { sessions?: unknown } | null)?.sessions
  } catch {
    return []
  }
  if (!Array.isArray(found)) return []

  return found.flatMap((one: unknown) => {
    const { id, via } = (one ?? {}) as { id?: unknown; via?: unknown }
    return typeof id === 'string' && via === 'fork' ? [id] : []
  })
}

/**
 * The IDs of the sessions that session `id` was carried on from. Claude Code
 * may go on with a conversation in another process, under a new ID and with
 * no word of the old one to a plugin; what says so is a line near the top of
 * the new session's transcript, where the search of a file stops. The form
 * is Claude Code's own and not documented, so one not as expected names none.
 *
 * Which project's folder under `claudeFolder` holds the transcript is not
 * known, and more than one may, so all are looked through for its name.
 */
export async function earlierSessions(run: CommandRunner, claudeFolder: string, id: string): Promise<string[]> {
  // The slash at the end has grep enter a folder that is a link.
  const argv = ['grep', '-rhF', '-m1', `--include=${id}.jsonl`, '"type":"derived-from"', `${claudeFolder}/projects/`]
  // grep calls it a failure when any folder could not be read, whatever it found.
  const said = await ranOrNull(run, argv, claudeFolder)

  return [...new Set((said?.stdout ?? '').split('\n').flatMap(forksIn))].filter(earlier => earlier !== id)
}

/** The ID that a transcript's line says its session went on under, or null when it says no such thing. */
const wentOnAs = (line: string): string | null => {
  try {
    const { type, continuedInSessionId } = (JSON.parse(line) ?? {}) as { type?: unknown; continuedInSessionId?: unknown }
    return type === 'continued-in' && typeof continuedInSessionId === 'string' ? continuedInSessionId : null
  } catch {
    return null
  }
}

/**
 * Those of the sessions `earlier` that ended by going on as session `id`,
 * which a line of their own transcripts says. A person's fork of a session has
 * none: that one may still be running, or be opened again.
 */
export async function endedAs(run: CommandRunner, claudeFolder: string, id: string, earlier: readonly string[]): Promise<string[]> {
  const isEnded = async (one: string) => {
    const argv = ['grep', '-rhF', `--include=${one}.jsonl`, '"type":"continued-in"', `${claudeFolder}/projects/`]
    const said = await ranOrNull(run, argv, claudeFolder)
    return (said?.stdout ?? '').split('\n').some(line => wentOnAs(line) === id)
  }
  const found = await Promise.all(earlier.map(isEnded))

  return earlier.filter((_, at) => found[at])
}
