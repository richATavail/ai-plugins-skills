/**
 * Where a session belongs, asked of `git` and the ledger's program because the
 * host does not say: the project its root is in, and the session its
 * conversation was carried on from. Each answer that cannot be had is no answer rather than an
 * error, since a session must be recorded somewhere all the same.
 */
import type { CommandRunner } from '../types'
import { isWholePath } from './paths.ts'
import type { Program } from './program.ts'

/** What a command printed, or null when it failed. */
const printed = async (run: CommandRunner, argv: readonly string[], cwd: string): Promise<string | null> => {
  const ran = await run(argv, cwd).catch(() => null)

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
  if (!isWholePath(tree)) return null
  const remote = (await printed(run, ['git', '-C', root, 'remote', 'get-url', '--push', 'origin'], root))?.trim()

  return { root: LINKED_TREE.exec(folder)?.[1] ?? tree, remote: remote || null }
}

/**
 * The lines of one type in the transcripts of `chats`, by the chat's ID; none
 * for each when they could not be looked for. Which project's folder under
 * `claudeFolder` holds a transcript is not known, and more than one may, so all
 * are looked through.
 */
async function linesOf(program: Program, claudeFolder: string, type: string, chats: readonly string[], isFirstOnly: boolean) {
  const asked = { folder: `${claudeFolder}/projects`, type, chats, is_first_only: isFirstOnly }
  const found = (await program('chats', asked).catch(() => ({}))) as Readonly<Record<string, readonly string[]>>

  return (chat: string): readonly string[] => found[chat] ?? []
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
 */
export async function earlierSessions(program: Program, claudeFolder: string, id: string): Promise<string[]> {
  const lines = await linesOf(program, claudeFolder, 'derived-from', [id], true)

  return [...new Set(lines(id).flatMap(forksIn))].filter(earlier => earlier !== id)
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
export async function endedAs(program: Program, claudeFolder: string, id: string, earlier: readonly string[]): Promise<string[]> {
  const lines = await linesOf(program, claudeFolder, 'continued-in', earlier, false)

  return earlier.filter(one => lines(one).some(line => wentOnAs(line) === id))
}
