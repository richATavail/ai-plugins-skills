/**
 * Which agents are a review's, so that what they use can be kept with it. An
 * agent is known by what it is told to do: the program and the workflow word
 * that, and nobody else tells an agent the same.
 */

/** An agent of a review: the run's folder, and what it does there; a helper is one that such an agent started. */
export type Part = { run: string; role: 'reviewer' | 'verifier' | 'helper' }

const RUN = '([^`\\n]+/\\.adversarial-review/\\d{8}T\\d{6}Z-[A-Za-z0-9]+)'
const REVIEWER = new RegExp(`^Read \`?${RUN}/brief\\.md\`? and follow it`, 'm')
const VERIFIER = new RegExp(`^The findings are of the review in \`${RUN}\`\\.$`, 'm')

/** What an agent with this prompt is of a review; null for any other agent. */
export const partOf = (prompt: string): Part | null => {
  const [, verified] = VERIFIER.exec(prompt) ?? []
  if (verified !== undefined) return { run: verified, role: 'verifier' }
  const [, reviewed] = REVIEWER.exec(prompt) ?? []

  return reviewed === undefined ? null : { run: reviewed, role: 'reviewer' }
}

/** Whether `run` is a run's folder, and no ID or a path from somewhere. */
export const isRunFolder = (run: unknown): run is string => typeof run === 'string' && /^(?:\/|[A-Za-z]:)/.test(run) && new RegExp(`^${RUN}$`).test(run)
