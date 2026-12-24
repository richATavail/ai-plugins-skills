/**
 * A review that a person picked in the terminal view and handed to this chat.
 * The view and the chats pass small files through a folder of the person's own,
 * and the plugin's program reads and writes them; see its `handoff.rs`. What
 * comes through is what was picked, and never a command: that is made here, as
 * the pane makes it.
 */
import type { Marks } from '../types'
import { isUnsafe, quote, reviewArgs, unsafeWords } from './tree.ts'

/** The folder both sides use, in the person's own. */
export const HANDOFF_FOLDER = '.claude/adversarial-review/handoff'

/** What a view hands over. */
export type Asked = {
  root: string
  what: { scope: 'branch'; base: string } | { scope: 'uncommitted' } | { scope: 'code'; marks: Marks }
  deep: boolean
}

/** Whether what lies in the folder may be for a chat: a view asks who is there, a review waits for it, or its own answer is left. */
export const isForChat = (names: readonly string[], chat: string): boolean =>
  names.some(name => name.startsWith('call-') || name.startsWith(`give-${chat}-`) || name === `chat-${chat}.json`)

/**
 * The arguments of `/adversarial-review` for a review that was handed over, or
 * why there are none. `cwd` is the folder the chat's session started in.
 */
export const argsFor = ({ root, what, deep }: Asked, cwd: string): { args: string } | { refusal: string } => {
  if (what.scope === 'code') return reviewArgs(what.marks, deep, root, cwd)
  const end = deep ? ' deep' : ''
  if (what.scope === 'uncommitted') return { args: `--uncommitted${end}` }
  if (isUnsafe(what.base)) return { refusal: unsafeWords(what.base) }

  return { args: `--branch ${quote(what.base)}${end}` }
}

/** The variables that say where a chat is. None is documented. */
export type Whereabouts = {
  CLAUDE_CODE_ENTRYPOINT?: string
  CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS?: string
  CLAUDE_CODE_CHILD_SESSION?: string
  ZED_ENVIRONMENT?: string
  __CFBundleIdentifier?: string
}

/**
 * Whether an IDE runs this chat through the `claude-agent-acp` adapter, as Zed
 * does. A person is at it, though Claude Code starts it as it would a script's
 * session. A `claude -p` run from the chat's own shell inherits the first two
 * variables, and the third says that it is such a run.
 */
export const isAdapterChat = (env: Whereabouts): boolean =>
  env.CLAUDE_CODE_ENTRYPOINT === 'sdk-ts' &&
  env.CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS === '1' &&
  env.CLAUDE_CODE_CHILD_SESSION === undefined

const APPS: ReadonlyMap<string, string> = new Map([
  ['cli', 'Claude Code'],
  ['claude-desktop', 'Claude Desktop'],
  ['claude-vscode', 'VS Code'],
])

/** The program a chat is in, for the person to know it by. */
export const appOf = (env: Whereabouts): string => {
  if (!isAdapterChat(env)) return APPS.get(env.CLAUDE_CODE_ENTRYPOINT ?? '') ?? 'Claude Code'

  return env.ZED_ENVIRONMENT !== undefined || env.__CFBundleIdentifier?.startsWith('dev.zed.') === true ? 'Zed' : 'Editor'
}

const NAME_LENGTH = 60

/**
 * What tells a chat from another: how its first prompt begins, as a plugin is
 * not told a chat's name. `''` for one without a prompt yet. What the host puts
 * in a person's turn, such as a command they ran, begins with a tag.
 */
export const nameOf = (messages: readonly { role: string; text: string }[]): string => {
  const first = messages.find(({ role, text }) => role === 'user' && text.trim() !== '' && !text.trimStart().startsWith('<'))
  const line = (first?.text ?? '').replace(/\s+/g, ' ').trim()

  return line.length > NAME_LENGTH ? `${line.slice(0, NAME_LENGTH - 1)}…` : line
}
