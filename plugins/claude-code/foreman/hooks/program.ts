/**
 * Foreman's own program, which the plugin carries. It keeps the record and has
 * all the rules; the plugin passes on what Claude and Claude Code say, JSON in
 * and JSON out. How it is started is passed in, since the plugin does so
 * through the host and the integration tests through Node.
 */
import { windowsPath } from './paths.ts'

/** What running one command printed. */
export type CommandResult = { exitCode: number; stdout: string; stderr: string; isStdoutTruncated?: boolean }

/** What the program is asked for. */
export type Ask = 'tool' | 'agents' | 'starting' | 'tick' | 'landed' | 'told' | 'compacting' | 'compacted' | 'agent_compacting' | 'turn' | 'take' | 'ended' | 'cut_off' | 'cost' | 'switch' | 'install'

/** Asks it, and gives its answer. Rejects with the program's own reason, or why there is none. */
export type Program = (ask: Ask, input: unknown) => Promise<unknown>

/** The machine as the host tells of it, in `uname`'s words but for `Windows_NT`. */
export type Machine = { sysname: string; machine: string }

const SYSTEMS: ReadonlyMap<string, string> = new Map([
  ['Darwin', 'macos'],
  ['Linux', 'linux'],
  ['Windows_NT', 'windows'],
])
const PROCESSORS: ReadonlyMap<string, string> = new Map([
  ['arm64', 'arm64'],
  ['aarch64', 'arm64'],
  ['x86_64', 'x86_64'],
])

export const isWindows = ({ sysname }: Machine): boolean => sysname === 'Windows_NT'

/** The build for a machine, by its path in the plugin's folder, or null when there is none. */
export const buildFor = (machine: Machine): string | null => {
  const [system, processor] = [SYSTEMS.get(machine.sysname), PROCESSORS.get(machine.machine)]
  if (system === undefined || processor === undefined) return null

  return `programs/${system}-${processor}/foreman${isWindows(machine) ? '.exe' : ''}`
}

/** Why nothing works on a machine without a build. */
export const noBuildFor = ({ sysname, machine }: Machine): string =>
  `foreman has no program for ${sysname} ${machine}. There are builds for macOS, Linux and Windows, each for ARM and for Intel or AMD.`

/** The person's home folder. On Windows `USERPROFILE` counts first, as for the program. */
export const homeFrom = (onWindows: boolean, env: { HOME?: string; USERPROFILE?: string }): string | undefined => {
  if (!onWindows) return env.HOME || undefined
  const home = env.USERPROFILE || env.HOME

  return home ? windowsPath(home) : undefined
}

/**
 * What is said where the program is not there: an update takes away the folder
 * of the version that an open chat still runs with.
 */
const GONE = "foreman's program is no longer where this chat looks for it, as after an update. Typing /reload-plugins in this chat brings it back; only the person can do that."

/**
 * The exit code by which the program says that the record is of a newer
 * foreman, and of nothing else: every other failure has another one.
 */
const TOO_OLD = 3

/** What Claude is told in either case. Without it, Claude would try again and again, or wait. */
const GO_ON_WITHOUT = 'tell them so. Until they have, go on without foreman and do not call its tools. Nothing in its record is lost.'

/**
 * The program of this chat is too old for the record, as when foreman was
 * updated and the chat was not loaded again. Its message is for the person, who
 * alone can mend it.
 */
export class TooOld extends Error {
  /** The same for Claude, who cannot do what the person is told to do. */
  readonly forClaude: string

  /**
   * @param isSinceLoad Whether it was so from the first look on: what was only
   *   just loaded is the newest that is installed, and to load it again alone
   *   mends nothing.
   */
  constructor(isSinceLoad = false) {
    super(
      isSinceLoad
        ? "foreman's record is of a newer foreman than the plugin that this chat was loaded with, so foreman does not work here. Update the plugin foreman first, and then type /reload-plugins in this chat. Nothing in the record is lost."
        : 'foreman was updated, and does not work in this chat until you type /reload-plugins. Nothing in its record is lost.',
    )
    this.forClaude = isSinceLoad
      ? `foreman's record is of a newer foreman than the plugin that this chat was loaded with. Only the person can mend that, by updating the plugin foreman first and then typing /reload-plugins in this chat: ${GO_ON_WITHOUT}`
      : `foreman was updated, and the program of this chat is too old for its record. Only the person can mend that, by typing /reload-plugins in this chat: ${GO_ON_WITHOUT}`
  }
}

/** The program as `start` runs it, given its arguments and its input. */
export const programOf =
  (start: (words: readonly string[], input: string) => Promise<CommandResult>): Program =>
  async (ask, input) => {
    let ran: CommandResult
    try {
      ran = await start(['plugin', ask], JSON.stringify(input))
    } catch (error) {
      throw new Error(String(error).includes('ENOENT') ? GONE : `foreman's program could not be run: ${String(error)}`)
    }
    if (ran.exitCode === TOO_OLD) throw new TooOld()
    if (ran.exitCode !== 0) throw new Error(ran.stderr.trim().replace(/^foreman: /, '') || `foreman's program exited ${ran.exitCode}`)
    if (ran.isStdoutTruncated === true) throw new Error("the answer of foreman's program was too long")
    try {
      return JSON.parse(ran.stdout)
    } catch {
      throw new Error("foreman's program gave no answer it could be read as")
    }
  }
