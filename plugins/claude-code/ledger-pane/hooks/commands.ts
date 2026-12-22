/**
 * What is said when a command-line tool gave no answer, whichever tool it
 * was. Apart from the modules that run or read the tools, since each of
 * them needs it.
 */

/** How the host words a command it stopped at the time limit, the limit in milliseconds. */
const TIMED_OUT = /still running after (\d+)ms/

/**
 * Why a command gave no answer, from the error its runner threw. One that
 * ran out of time is told apart from one that would not start: the first is
 * there and slow, and looking for a missing program would mislead. An error
 * worded in no way known here is given as it is.
 */
export const runFailure = (program: string, error: unknown): string => {
  const limit = TIMED_OUT.exec(String(error))?.[1]

  return limit === undefined ? `could not run ${program}: ${String(error)}` : `${program} took longer than ${Number(limit) / 1000} seconds`
}
