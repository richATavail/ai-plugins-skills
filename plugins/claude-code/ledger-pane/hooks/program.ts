/**
 * The ledger's own program, which the plugin carries. A hooks module has no
 * database and can count on few commands, Windows having neither `sqlite3`
 * nor `grep`, so the program does what the plugin cannot: one job a run, as
 * `ledger-pane plugin <job>`, JSON in and JSON out. How it is started is
 * passed in, since the plugin does so through the host and the integration
 * tests through Node.
 */
import type { CommandResult } from '../types'
import { runFailure } from './commands.ts'
import { windowsPath } from './paths.ts'

/**
 * A job of the program's: `sql` runs a script on a database and gives the last
 * rows, `copy` makes the copy kept from before an upgrade, `chats` finds lines in
 * transcripts, `project` tells which project a folder is in, and `install` copies
 * the program to a folder, and `open` opens what a link leads to. Rejects with the program's own reason, or why there is
 * none.
 */
export type Program = (job: 'sql' | 'copy' | 'chats' | 'project' | 'install' | 'open', input: unknown) => Promise<unknown>

/** What the pane calls the program, which the person did not install and may not know of. */
const PROGRAM = 'the ledger’s program'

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

/**
 * The build for a machine, by its path in the plugin's folder, or null when
 * there is none. Not in `bin/`, which the host puts on the path of the
 * commands it runs: a person's own `ledger-pane` would then be hidden.
 */
export const buildFor = (machine: Machine): string | null => {
  const [system, processor] = [SYSTEMS.get(machine.sysname), PROCESSORS.get(machine.machine)]
  if (system === undefined || processor === undefined) return null

  return `programs/${system}-${processor}/ledger-pane${isWindows(machine) ? '.exe' : ''}`
}

/** Why there is no ledger on a machine without a build. */
export const noBuildFor = ({ sysname, machine }: Machine): string =>
  `there is no build of ${PROGRAM} for ${sysname} ${machine}. There are builds for macOS, Linux and Windows, each for ARM and for Intel or AMD.`

/**
 * The person's home folder, or undefined when the environment does not say.
 * On Windows `USERPROFILE` counts first, as for the program run by itself: a
 * Unix shell there may set `HOME` to a folder of its own, and the pane and
 * the program's view would then show two ledgers.
 */
export const homeFrom = (onWindows: boolean, env: { HOME?: string; USERPROFILE?: string }): string | undefined => {
  if (!onWindows) return env.HOME || undefined
  const home = env.USERPROFILE || env.HOME

  return home ? windowsPath(home) : undefined
}

/**
 * What is said where the program is not there: an update takes away the folder
 * of the version that an open chat still runs with.
 */
const GONE = `${PROGRAM} is no longer where this chat looks for it, as after an update. Typing /reload-plugins in this chat brings it back; only the person can do that.`

/** The program as `start` runs it, given a job and its input. */
export const programOf =
  (start: (job: string, input: string) => Promise<CommandResult>): Program =>
  async (job, input) => {
    let ran: CommandResult
    try {
      ran = await start(job, JSON.stringify(input))
    } catch (error) {
      throw new Error(String(error).includes('ENOENT') ? GONE : runFailure(PROGRAM, error))
    }
    if (ran.exitCode !== 0) throw new Error(ran.stderr.trim() || `${PROGRAM} exited ${ran.exitCode}`)
    if (ran.isStdoutTruncated === true) throw new Error(`the answer of ${PROGRAM} was too long`)
    try {
      return JSON.parse(ran.stdout)
    } catch {
      throw new Error(`${PROGRAM} gave no answer it could be read as`)
    }
  }
