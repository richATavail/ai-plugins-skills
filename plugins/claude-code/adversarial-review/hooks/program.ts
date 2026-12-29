/**
 * The review's own program, which the plugin carries. It keeps the runs: which
 * files a review is to read, what reviewers found, and what became of it. It
 * does one job a run, JSON in and JSON out, and needs nothing installed. How it
 * is started is passed in, since the plugin does so through the host and the
 * integration tests through Node.
 */
import type { CommandResult } from '../types'
import { windowsPath } from './paths.ts'

/** A job: one of Claude's tools, or one the plugin asks for itself. */
export type Job = readonly ['tool', 'start' | 'target' | 'run' | 'note' | 'delete'] | readonly ['plugin', 'open' | 'meet' | 'install' | 'where' | 'used' | 'saw']

/** Does a job and gives its answer. Rejects with the program's own reason, or why there is none. */
export type Program = (job: Job, input: unknown) => Promise<unknown>

/** What it is called to a person or an agent, who may not know that there is one. */
const PROGRAM = 'the review’s program'

/** How the host words a command it stopped at the time limit, the limit in milliseconds. */
const TIMED_OUT = /still running after (\d+)ms/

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
 * there is none. Not in `bin/`, which the host puts on the path of the commands
 * it runs.
 */
export const buildFor = (machine: Machine): string | null => {
  const [system, processor] = [SYSTEMS.get(machine.sysname), PROCESSORS.get(machine.machine)]
  if (system === undefined || processor === undefined) return null

  return `programs/${system}-${processor}/adversarial-review${isWindows(machine) ? '.exe' : ''}`
}

/** Why there are no reviews on a machine without a build. */
export const noBuildFor = ({ sysname, machine }: Machine): string =>
  `there is no build of ${PROGRAM} for ${sysname} ${machine}. There are builds for macOS, Linux and Windows, each for ARM and for Intel or AMD.`

/**
 * The person's home folder, or undefined when the environment does not say. On
 * Windows `USERPROFILE` counts first, as for the program: a Unix shell there may
 * set `HOME` to a folder of its own.
 */
export const homeFrom = (onWindows: boolean, env: { HOME?: string; USERPROFILE?: string }): string | undefined => {
  if (!onWindows) return env.HOME || undefined
  const home = env.USERPROFILE || env.HOME

  return home ? windowsPath(home) : undefined
}

/** Why the program gave no answer: one that ran out of time is there and slow. */
const failure = (error: unknown): string => {
  const limit = TIMED_OUT.exec(String(error))?.[1]

  return limit === undefined ? `could not run ${PROGRAM}: ${String(error)}` : `${PROGRAM} took longer than ${Number(limit) / 1000} seconds`
}

/**
 * What is said where the program is not there: an update takes away the folder
 * of the version that an open chat still runs with.
 */
const GONE = `${PROGRAM} is no longer where this chat looks for it, as after an update. Typing /reload-plugins in this chat brings it back; only the person can do that.`

/** The program as `start` runs it, given a job's words and its input. */
export const programOf =
  (start: (job: Job, input: string) => Promise<CommandResult>): Program =>
  async (job, input) => {
    let ran: CommandResult
    try {
      ran = await start(job, JSON.stringify(input))
    } catch (error) {
      throw new Error(String(error).includes('ENOENT') ? GONE : failure(error))
    }
    if (ran.exitCode !== 0) throw new Error(ran.stderr.trim() || `${PROGRAM} exited ${ran.exitCode}`)
    if (ran.isStdoutTruncated === true) throw new Error(`the answer of ${PROGRAM} was too long`)
    try {
      return JSON.parse(ran.stdout)
    } catch {
      throw new Error(`${PROGRAM} gave no answer it could be read as`)
    }
  }
